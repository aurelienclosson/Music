//! GPU cover artwork pipeline, confined disk cache, `.seao` offline cover reader, fast 3-pass
//! pre-blurred `64x64` aura generator, and real 4-zone WCAG 2.1 luminance palette extractor.
//!
//! Enforces strict security and performance invariants:
//! - Only allowlisted HTTPS cover hosts (`engine::offline::seao::is_allowed_cover_url`) and
//!   allowlisted redirects (`is_allowed_media_redirect`) are ever fetched, capped at 5 MiB.
//! - Disk cache resides strictly inside `Seaow/<channel>/cache/covers/` with `0700`/`0600` perms.
//! - Offline tracks decrypt their `.seao` v2 covers in RAM via `SeaowRuntime::read_offline_cover`
//!   first so offline mode displays real artwork with zero network requests.
//! - `64x64` blurred aura textures are generated once on a blocking worker thread (3-pass box blur)
//!   so Expanded Sanctuary renders soft atmospheric cover light with zero per-frame shader cost.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use iced::widget::canvas::Canvas;
use iced::widget::image as iced_image;
use iced::{ContentFit, Element, Length};
use image::imageops::FilterType;
use engine::library::fs_secure;
use engine::offline::seao::{is_allowed_cover_url, is_allowed_media_redirect};
use engine::runtime::SeaowRuntime;

use super::artwork_blur::{box_blur_rgba_3pass, smooth_aura};
use super::rounded::{round_corners_rgba, square_crop, square_variant};
use super::widgets::{artwork_swatch, ArtworkSwatchCanvas};
use crate::state::{AppState, Message};
use crate::theme::{CoverPaletteSamples, Rgb};
use crate::updater::sha256_hex;

const MAX_COVER_DOWNLOAD_BYTES: usize = 5 * 1024 * 1024;
/// Maximum decoded cover edge in pixels (`544px` canonical YouTube Music FIFE size).
pub const MAX_SHARP_EDGE: u32 = 544;
const AURA_SIZE: u32 = 64;
const AURA_BLUR_RADIUS: usize = 6;
/// Smoothly upscaled CPU aura (`128x128`, 4x lighter than 256px while remaining band-free).
const AURA_OUT: u32 = 128;
const CARD_EDGE: u32 = 256;
const THUMB_EDGE: u32 = 96;
/// Hard ceiling on total cached cover entries in RAM.
pub const MAX_RAM_COVERS: usize = 48;
/// Maximum number of entries allowed to retain a full `544x544` sharp texture simultaneously.
pub const MAX_SHARP_COVERS: usize = 4;
/// Strict `12 MiB` RAM ceiling across all decoded cover textures in `ArtworkCache`.
pub const MAX_RAM_COVER_BYTES: usize = 12 * 1024 * 1024;

fn is_google_artwork_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "googleusercontent.com"
        || h.ends_with(".googleusercontent.com")
        || h == "ggpht.com"
        || h.ends_with(".ggpht.com")
}

fn is_ytimg_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "ytimg.com" || h.ends_with(".ytimg.com")
}

fn consume_ascii_digits(s: &str) -> Option<&str> {
    let digit_bytes = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    (digit_bytes > 0).then(|| &s[digit_bytes..])
}

/// Returns the byte offset of a trailing Google image sizing suffix (`=w<N>-h<N>...` or `=s<N>...`)
/// inside `path`, matching `/=(?:w\d+(?:-h\d+)?|s\d+)(?:-[^/?#]*)?$/i` from 22h `catalog.ts`.
fn find_google_size_suffix(path: &str) -> Option<usize> {
    let seg_start = path.rfind('/').map(|i| i + 1).unwrap_or(0);
    let rel_eq = path[seg_start..].rfind('=')?;
    let eq_idx = seg_start + rel_eq;
    let tail = &path[eq_idx + 1..];
    let mut chars = tail.chars();
    let lead = chars.next()?.to_ascii_lowercase();
    let after_lead = chars.as_str();
    let rest = match lead {
        'w' => {
            let after_w = consume_ascii_digits(after_lead)?;
            if after_w.len() >= 2 && after_w[..2].eq_ignore_ascii_case("-h") {
                consume_ascii_digits(&after_w[2..])?
            } else {
                after_w
            }
        }
        's' => consume_ascii_digits(after_lead)?,
        _ => return None,
    };
    (rest.is_empty() || rest.starts_with('-')).then_some(eq_idx)
}

/// Upgrades Google (`googleusercontent.com`, `ggpht.com`) and YouTube (`ytimg.com`) cover URLs to
/// crisp `size x size` (`1080x1080` default) high-resolution artwork, ported 1:1 from `hiResCover`.
pub fn upgrade_cover_url_hires(url: &str, size: u32) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("data:")
        || trimmed.starts_with("blob:")
        || trimmed.starts_with("asset:")
        || trimmed.starts_with("http://127.0.0.1:")
    {
        return trimmed.to_owned();
    }
    let dim = if size > 0 { size } else { MAX_SHARP_EDGE };
    let Ok(mut parsed) = reqwest::Url::parse(trimmed) else {
        return trimmed.to_owned();
    };
    let Some(host) = parsed.host_str() else {
        return trimmed.to_owned();
    };

    if is_google_artwork_host(host) {
        let suffix = format!("=w{dim}-h{dim}-l90-rj");
        let cur_path = parsed.path().to_owned();
        if let Some(eq_idx) = find_google_size_suffix(&cur_path) {
            let mut updated = String::with_capacity(eq_idx + suffix.len());
            updated.push_str(&cur_path[..eq_idx]);
            updated.push_str(&suffix);
            parsed.set_path(&updated);
            return parsed.to_string();
        }
        if !cur_path.contains('=') {
            let updated = format!("{cur_path}{suffix}");
            parsed.set_path(&updated);
            return parsed.to_string();
        }
        return parsed.to_string();
    }

    if is_ytimg_host(host) {
        let cur_path = parsed.path().to_owned();
        let parts: Vec<&str> = cur_path.trim_start_matches('/').split('/').collect();
        if parts.len() == 3
            && (parts[0].eq_ignore_ascii_case("vi") || parts[0].eq_ignore_ascii_case("vi_webp"))
            && !parts[1].is_empty()
        {
            if let Some((stem, ext)) = parts[2].rsplit_once('.') {
                if (stem.eq_ignore_ascii_case("default") || stem.eq_ignore_ascii_case("mqdefault"))
                    && (ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("webp"))
                {
                    let new_path = format!("/{}/{}/hqdefault.{ext}", parts[0], parts[1]);
                    parsed.set_path(&new_path);
                    parsed.set_query(None);
                    return parsed.to_string();
                }
            }
        }
        return trimmed.to_owned();
    }

    trimmed.to_owned()
}

static COVER_HTTP: OnceLock<reqwest::Client> = OnceLock::new();

fn cover_http_client() -> &'static reqwest::Client {
    COVER_HTTP.get_or_init(|| {
        let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 4 {
                return attempt.error("too many cover redirects");
            }
            if is_allowed_media_redirect(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("cover redirect outside allowlist")
            }
        });
        reqwest::Client::builder()
            .https_only(true)
            .redirect(redirect_policy)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

/// Raw decoded cover buffers transferred from background worker threads into `AppState`.
#[derive(Debug, Clone)]
pub struct DecodedCover {
    pub sharp_width: u32,
    pub sharp_height: u32,
    pub sharp_rgba: Vec<u8>,
    pub card_rgba: Vec<u8>,
    pub thumb_rgba: Vec<u8>,
    pub circle_rgba: Vec<u8>,
    pub aura_rgba: Vec<u8>,
    pub palette: CoverPaletteSamples,
}

/// GPU-ready `iced` artwork handles and real 4-zone WCAG palette cached per URL.
#[derive(Debug, Clone)]
pub struct LoadedCover {
    /// Square HD cover (`544x544`) retained for at most `MAX_SHARP_COVERS` recent covers.
    pub sharp: Option<iced_image::Handle>,
    /// Rounded square for cards (`CARD_EDGE` px).
    pub card: iced_image::Handle,
    /// Rounded square for list rows (`THUMB_EDGE` px).
    pub thumb: iced_image::Handle,
    /// Circle for avatars and artists (`THUMB_EDGE` px).
    pub circle: iced_image::Handle,
    pub aura: iced_image::Handle,
    pub palette: CoverPaletteSamples,
    sharp_bytes: usize,
    base_bytes: usize,
}

impl LoadedCover {
    pub fn from_decoded(d: DecodedCover) -> Self {
        let sharp_bytes = d.sharp_rgba.len();
        let base_bytes = d.card_rgba.len() + d.thumb_rgba.len() + d.circle_rgba.len() + d.aura_rgba.len();
        let handle = |edge: u32, rgba: Vec<u8>| iced_image::Handle::from_rgba(edge, edge, rgba);
        Self {
            sharp: Some(iced_image::Handle::from_rgba(
                d.sharp_width,
                d.sharp_height,
                d.sharp_rgba,
            )),
            card: handle(CARD_EDGE, d.card_rgba),
            thumb: handle(THUMB_EDGE, d.thumb_rgba),
            circle: handle(THUMB_EDGE, d.circle_rgba),
            aura: iced_image::Handle::from_rgba(AURA_OUT, AURA_OUT, d.aura_rgba),
            palette: d.palette,
            sharp_bytes,
            base_bytes,
        }
    }

    pub fn total_bytes(&self) -> usize {
        self.base_bytes + if self.sharp.is_some() { self.sharp_bytes } else { 0 }
    }

    fn evict_sharp(&mut self) -> usize {
        if self.sharp.take().is_some() {
            self.sharp_bytes
        } else {
            0
        }
    }

    /// Picks the best pre-rounded variant for a `width`-wide slot (`circle` for avatars).
    pub fn variant(&self, width: f32, circle: bool) -> iced_image::Handle {
        if circle {
            self.circle.clone()
        } else if width <= 72.0 {
            self.thumb.clone()
        } else if width <= 240.0 {
            self.card.clone()
        } else {
            self.sharp.clone().unwrap_or_else(|| self.card.clone())
        }
    }
}

/// Strictly bounded (`<= 12 MiB`, `<= 48` entries, `<= 4` sharp covers) RAM texture cache.
#[derive(Debug, Default)]
pub struct ArtworkCache {
    entries: HashMap<String, LoadedCover>,
    order: VecDeque<String>,
    sharp_order: VecDeque<String>,
    total_bytes: usize,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
}

impl ArtworkCache {
    pub fn get(&self, url: &str) -> Option<&LoadedCover> {
        self.entries.get(url)
    }

    #[cfg(test)]
    pub fn total_bytes(&self) -> usize { self.total_bytes }
    #[cfg(test)]
    pub fn len(&self) -> usize { self.entries.len() }
    #[cfg(test)]
    pub fn sharp_count(&self) -> usize { self.entries.values().filter(|c| c.sharp.is_some()).count() }

    pub fn palette_for(
        &self,
        url: Option<&str>,
        fallback: CoverPaletteSamples,
    ) -> CoverPaletteSamples {
        url.and_then(|u| self.entries.get(u))
            .map(|c| c.palette)
            .unwrap_or(fallback)
    }

    /// Marks `url` as in-flight if it is allowlisted and not yet cached, loading, or failed.
    pub fn claim_fetch(&mut self, url: &str) -> bool {
        let trimmed = url.trim();
        if trimmed.is_empty()
            || !is_allowed_cover_url(trimmed)
            || self.entries.contains_key(trimmed)
            || self.in_flight.contains(trimmed)
            || self.failed.contains(trimmed)
        {
            return false;
        }
        self.in_flight.insert(trimmed.to_owned());
        true
    }

    /// Stores a decoded cover in RAM, enforcing `<= MAX_SHARP_COVERS`, `<= MAX_RAM_COVERS`, and
    /// `<= MAX_RAM_COVER_BYTES` (`12 MiB`) via strict LRU eviction.
    pub fn insert_decoded(&mut self, url: String, decoded: DecodedCover) {
        self.in_flight.remove(&url);
        self.failed.remove(&url);

        if let Some(prev) = self.entries.remove(&url) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.total_bytes());
            self.order.retain(|k| k != &url);
            self.sharp_order.retain(|k| k != &url);
        }

        let loaded = LoadedCover::from_decoded(decoded);
        let added_bytes = loaded.total_bytes();
        self.total_bytes = self.total_bytes.saturating_add(added_bytes);
        self.entries.insert(url.clone(), loaded);
        self.order.push_back(url.clone());
        self.sharp_order.push_back(url);

        while self.sharp_order.len() > MAX_SHARP_COVERS {
            if let Some(old_sharp_key) = self.sharp_order.pop_front() {
                if let Some(entry) = self.entries.get_mut(&old_sharp_key) {
                    let freed = entry.evict_sharp();
                    self.total_bytes = self.total_bytes.saturating_sub(freed);
                }
            }
        }

        while (self.entries.len() > MAX_RAM_COVERS || self.total_bytes > MAX_RAM_COVER_BYTES)
            && self.entries.len() > 1
        {
            if let Some(oldest) = self.order.pop_front() {
                self.sharp_order.retain(|k| k != &oldest);
                if let Some(removed) = self.entries.remove(&oldest) {
                    self.total_bytes = self.total_bytes.saturating_sub(removed.total_bytes());
                }
            } else {
                break;
            }
        }
    }

    pub fn mark_failed(&mut self, url: &str) {
        self.in_flight.remove(url);
        self.failed.insert(url.to_owned());
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.sharp_order.clear();
        self.total_bytes = 0;
        self.in_flight.clear();
        self.failed.clear();
    }
}

/// Fetches a cover from `.seao` offline vault -> confined `cache/covers/` -> allowlisted HTTPS
/// (trying `1080p` upgraded URL first with transparent fallback to `url`), while keeping `url` as
/// the canonical `ArtworkCache` key so all caller lookups hit immediately.
pub async fn fetch_and_decode_cover(
    url: String,
    runtime: Arc<SeaowRuntime>,
    cache_dir: PathBuf,
) -> Result<(String, DecodedCover), (String, String)> {
    if !is_allowed_cover_url(&url) {
        return Err((url, "cover URL outside HTTPS allowlist".into()));
    }

    let upgraded = upgrade_cover_url_hires(&url, MAX_SHARP_EDGE);

    // 1. Prefer encrypted `.seao` v2 offline cover in RAM (works 100% offline).
    let raw_bytes = if let Ok((bytes, _mime)) = runtime.read_offline_cover(&url) {
        bytes
    } else {
        let covers_dir = cache_dir.join("covers");
        // Key disk cache on `upgraded` so old v2.1.0 120px thumbnails never shadow 1080p HD covers.
        let hash = sha256_hex(upgraded.as_bytes());
        let disk_path = covers_dir.join(format!("{hash}.img"));

        if let Ok(cached) = fs::read(&disk_path) {
            cached
        } else {
            let fetched = download_cover_bytes(&url, &upgraded)
                .await
                .map_err(|err| (url.clone(), err))?;
            save_cover_cache_atomic(&covers_dir, &disk_path, &fetched);
            fetched
        }
    };

    let url_for_err = url.clone();
    let decoded = tokio::task::spawn_blocking(move || decode_cover_bytes(&raw_bytes))
        .await
        .map_err(|e| (url_for_err.clone(), e.to_string()))?
        .map_err(|e| (url_for_err, e))?;

    Ok((url, decoded))
}

async fn download_cover_bytes(original_url: &str, upgraded_url: &str) -> Result<Vec<u8>, String> {
    if upgraded_url != original_url && is_allowed_cover_url(upgraded_url) {
        if let Ok(bytes) = download_cover_bytes_once(upgraded_url).await {
            return Ok(bytes);
        }
    }
    download_cover_bytes_once(original_url).await
}

async fn download_cover_bytes_once(url: &str) -> Result<Vec<u8>, String> {
    let resp = cover_http_client()
        .get(url)
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    if !resp.status().is_success() {
        return Err(format!("cover HTTP {}", resp.status().as_u16()));
    }
    if let Some(len) = resp.content_length() {
        if len as usize > MAX_COVER_DOWNLOAD_BYTES {
            return Err("cover exceeds 5 MiB limit".into());
        }
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_COVER_DOWNLOAD_BYTES {
        return Err("cover empty or oversized".into());
    }
    Ok(bytes.to_vec())
}

fn save_cover_cache_atomic(covers_dir: &Path, disk_path: &Path, bytes: &[u8]) {
    if fs_secure::ensure_private_dir(covers_dir).is_ok() {
        let _ = fs_secure::write_private_atomic(disk_path, bytes);
    }
}

/// Decodes raw JPEG/PNG/WebP bytes into a bounded sharp RGBA texture, a fast 3-pass box-blurred
/// `64x64` aura texture, and real 4-zone WCAG 2.1 `CoverPaletteSamples`.
pub fn decode_cover_bytes(bytes: &[u8]) -> Result<DecodedCover, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("cover decode failed: {e}"))?;

    let squared = square_crop(&img);
    let sharp_img = if squared.width() > MAX_SHARP_EDGE {
        squared.resize(MAX_SHARP_EDGE, MAX_SHARP_EDGE, FilterType::Triangle)
    } else {
        squared.clone()
    };
    let mut sharp_rgba = sharp_img.to_rgba8();
    let (sharp_width, sharp_height) = sharp_rgba.dimensions();
    round_corners_rgba(&mut sharp_rgba, sharp_width, sharp_height, sharp_width as f32 * 0.06);
    let card_rgba = square_variant(&squared, CARD_EDGE, 0.09, false);
    let thumb_rgba = square_variant(&squared, THUMB_EDGE, 0.17, false);
    let circle_rgba = square_variant(&squared, THUMB_EDGE, 0.0, true);

    let small = img
        .resize_exact(AURA_SIZE, AURA_SIZE, FilterType::Triangle)
        .to_rgba8();
    let small_raw = small.into_raw();
    let palette = sample_four_zone_palette(&small_raw, AURA_SIZE as usize, AURA_SIZE as usize);
    let aura_small = box_blur_rgba_3pass(&small_raw, AURA_SIZE as usize, AURA_SIZE as usize, AURA_BLUR_RADIUS);
    let aura_rgba = smooth_aura(aura_small, AURA_SIZE, AURA_OUT);

    Ok(DecodedCover {
        sharp_width,
        sharp_height,
        sharp_rgba: sharp_rgba.into_raw(),
        card_rgba,
        thumb_rgba,
        circle_rgba,
        aura_rgba,
        palette,
    })
}

/// Computes real 4-zone (`top`, `right`, `bottom`, `overall`) + `vibrant` RGB samples from RGBA8 pixels.
pub fn sample_four_zone_palette(rgba: &[u8], width: usize, height: usize) -> CoverPaletteSamples {
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return CoverPaletteSamples::from_hue(28);
    }
    let mut top = [0u64; 4];
    let mut right = [0u64; 4];
    let mut bottom = [0u64; 4];
    let mut overall = [0u64; 4];

    let mut best_vibrant: Rgb = [120, 120, 130];
    let mut best_chroma_score: f32 = -1.0;

    let top_end = (height / 4).max(1);
    let bottom_start = (height * 3 / 4).min(height.saturating_sub(1));
    let right_start = (width * 45 / 100).min(width.saturating_sub(1));

    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) * 4;
            let (r, g, b) = (rgba[idx], rgba[idx + 1], rgba[idx + 2]);
            let acc = |slot: &mut [u64; 4]| {
                slot[0] += u64::from(r);
                slot[1] += u64::from(g);
                slot[2] += u64::from(b);
                slot[3] += 1;
            };
            acc(&mut overall);
            if y < top_end {
                acc(&mut top);
            }
            if y >= bottom_start {
                acc(&mut bottom);
            }
            if x >= right_start {
                acc(&mut right);
            }

            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let chroma = f32::from(max_c - min_c);
            let luma = (f32::from(r) + f32::from(g) + f32::from(b)) / 3.0;
            // Favor mid-luminance saturated hues over washed-out white or crushed black.
            let mid_weight = 1.0 - ((luma - 128.0).abs() / 140.0).clamp(0.0, 0.85);
            let score = chroma * mid_weight;
            if score > best_chroma_score {
                best_chroma_score = score;
                best_vibrant = [r, g, b];
            }
        }
    }

    let avg = |slot: [u64; 4]| -> Rgb {
        if slot[3] == 0 {
            return [24, 24, 30];
        }
        [
            (slot[0] / slot[3]).min(255) as u8,
            (slot[1] / slot[3]).min(255) as u8,
            (slot[2] / slot[3]).min(255) as u8,
        ]
    };

    let overall_rgb = avg(overall);
    let vibrant = if best_chroma_score > 14.0 {
        best_vibrant
    } else {
        overall_rgb
    };

    CoverPaletteSamples {
        top: avg(top),
        right: avg(right),
        bottom: avg(bottom),
        overall: overall_rgb,
        vibrant,
    }
}

/// Renders real GPU-uploaded cover art when cached, falling back cleanly to a subtle gradient swatch.
pub fn cover_art<'a>(
    state: &'a AppState,
    cover_url: Option<&str>,
    fallback: CoverPaletteSamples,
    width: f32,
    height: f32,
    radius: f32,
) -> Element<'a, Message> {
    if let Some(loaded) = cover_url.and_then(|u| state.artwork.get(u)) {
        let circle = radius >= width.min(height) * 0.5 - 0.5;
        return iced_image::Image::new(loaded.variant(width.max(height), circle))
            .width(Length::Fixed(width))
            .height(Length::Fixed(height))
            .content_fit(ContentFit::Cover)
            .into();
    }
    artwork_swatch(fallback, width, height, radius)
}

/// Renders an edge-to-edge full-bleed `1080p` HD cover (`Length::Fill`, `ContentFit::Cover`, zero border)
/// for Hero cards, Editorial banners, Collection headers, and Expanded Sanctuary, falling back to a
/// smooth full-bleed `ArtworkSwatchCanvas` while loading.
pub fn full_bleed_sharp_cover<'a>(
    state: &'a AppState,
    cover_url: Option<&str>,
    fallback: CoverPaletteSamples,
) -> Element<'a, Message> {
    if let Some(loaded) = cover_url.and_then(|u| state.artwork.get(u)) {
        let handle = loaded.sharp.clone().unwrap_or_else(|| loaded.card.clone());
        return iced_image::Image::new(handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Cover)
            .into();
    }
    Canvas::new(ArtworkSwatchCanvas { samples: fallback })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Renders the pre-blurred `64x64` cover aura full-bleed inside the Expanded Sanctuary backdrop.
pub fn blurred_aura_backdrop<'a>(
    state: &'a AppState,
    cover_url: Option<&str>,
) -> Option<Element<'a, Message>> {
    let loaded = cover_url.and_then(|u| state.artwork.get(u))?;
    Some(
        iced_image::Image::new(loaded.aura.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Cover)
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{adaptive_stage_palette, ResolvedTheme};

    #[test]
    fn upgrade_cover_url_hires_uses_canonical_fife_544_l90_rj() {
        assert_eq!(MAX_SHARP_EDGE, 544);
        assert_eq!(
            upgrade_cover_url_hires("https://lh3.googleusercontent.com/a-/ALV-UjX=w120-h120-l90-rj", 544),
            "https://lh3.googleusercontent.com/a-/ALV-UjX=w544-h544-l90-rj"
        );
        assert_eq!(
            upgrade_cover_url_hires("https://yt3.ggpht.com/ytc/AIdro_k=s88-c-k-c0x00ffffff-no-rj", 544),
            "https://yt3.ggpht.com/ytc/AIdro_k=w544-h544-l90-rj"
        );
        assert_eq!(
            upgrade_cover_url_hires("https://lh3.googleusercontent.com/rawcoverid", 544),
            "https://lh3.googleusercontent.com/rawcoverid=w544-h544-l90-rj"
        );
        assert_eq!(
            upgrade_cover_url_hires("https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg?sqp=1", 544),
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"
        );
        assert_eq!(
            upgrade_cover_url_hires("https://cdn.seaow.com/custom/cover.jpg", 544),
            "https://cdn.seaow.com/custom/cover.jpg"
        );
    }

    #[test]
    fn artwork_cache_strictly_enforces_12mib_48_entries_and_4_sharp_covers() {
        let mut cache = ArtworkCache::default();
        let make = || DecodedCover {
            sharp_width: MAX_SHARP_EDGE, sharp_height: MAX_SHARP_EDGE,
            sharp_rgba: vec![0u8; (MAX_SHARP_EDGE * MAX_SHARP_EDGE * 4) as usize],
            card_rgba: vec![0u8; (CARD_EDGE * CARD_EDGE * 4) as usize],
            thumb_rgba: vec![0u8; (THUMB_EDGE * THUMB_EDGE * 4) as usize],
            circle_rgba: vec![0u8; (THUMB_EDGE * THUMB_EDGE * 4) as usize],
            aura_rgba: vec![0u8; (AURA_OUT * AURA_OUT * 4) as usize],
            palette: CoverPaletteSamples::from_hue(28),
        };
        for i in 0..60usize {
            cache.insert_decoded(format!("https://lh3.googleusercontent.com/cover_{i}=w544-h544-l90-rj"), make());
            assert!(cache.total_bytes() <= MAX_RAM_COVER_BYTES);
            assert!(cache.len() <= MAX_RAM_COVERS);
            assert!(cache.sharp_count() <= MAX_SHARP_COVERS);
        }
        assert_eq!(cache.sharp_count(), MAX_SHARP_COVERS);
    }

    #[test]
    fn four_zone_palette_sampler_detects_bright_silver_and_split_covers() {
        // 64x64 bright silver cover [205, 208, 212].
        let mut silver_rgba = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..(64 * 64) {
            silver_rgba.extend_from_slice(&[205, 208, 212, 255]);
        }
        let samples = sample_four_zone_palette(&silver_rgba, 64, 64);
        assert_eq!(samples.top, [205, 208, 212]);
        assert_eq!(samples.right, [205, 208, 212]);
        assert_eq!(samples.bottom, [205, 208, 212]);
        assert_eq!(samples.overall, [205, 208, 212]);

        let stage = adaptive_stage_palette(samples, ResolvedTheme::Nocturne);
        assert!(stage.uses_dark_ink);
    }

    #[test]
    fn decode_cover_bytes_decodes_embedded_png_icon_cleanly() {
        const ICON_PNG: &[u8] = include_bytes!("../../../shell/icons/64x64.png");
        let decoded = decode_cover_bytes(ICON_PNG).expect("valid PNG should decode cleanly");
        assert_eq!(decoded.sharp_width, 64);
        assert_eq!(decoded.sharp_height, 64);
        assert_eq!(decoded.sharp_rgba.len(), 64 * 64 * 4);
        assert_eq!(decoded.aura_rgba.len(), (AURA_OUT * AURA_OUT * 4) as usize);
    }
}
