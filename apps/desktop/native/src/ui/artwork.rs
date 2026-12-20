//! GPU cover artwork pipeline, confined disk cache, `.seao` offline cover reader, fast 3-pass
//! pre-blurred `64x64` aura generator, and real 4-zone WCAG 2.1 luminance palette extractor.
//!
//! Enforces strict security and performance invariants:
//! - Only allowlisted HTTPS cover hosts (`seaowcore::offline::seao::is_allowed_cover_url`) and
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
use iced::widget::{container, image as iced_image};
use iced::{Border, Color, ContentFit, Element, Length};
use image::imageops::FilterType;
use seaowcore::library::fs_secure;
use seaowcore::offline::seao::{is_allowed_cover_url, is_allowed_media_redirect};
use seaowcore::runtime::SeaowRuntime;

use super::widgets::{artwork_swatch, ArtworkSwatchCanvas};
use crate::state::{AppState, Message};
use crate::theme::{CoverPaletteSamples, Rgb};
use crate::updater::sha256_hex;

const MAX_COVER_DOWNLOAD_BYTES: usize = 5 * 1024 * 1024;
/// Maximum decoded cover edge in pixels (`1080p` Retina HD for Hero, Headers, and Sanctuary).
pub const MAX_SHARP_EDGE: u32 = 1080;
const AURA_SIZE: u32 = 64;
const AURA_BLUR_RADIUS: usize = 6;
const MAX_RAM_COVERS: usize = 128;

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
        let suffix = format!("=w{dim}-h{dim}-l92-rj");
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
    pub aura_rgba: Vec<u8>,
    pub palette: CoverPaletteSamples,
}

/// GPU-ready `iced` artwork handles and real 4-zone WCAG palette cached per URL.
#[derive(Debug, Clone)]
pub struct LoadedCover {
    pub sharp: iced_image::Handle,
    pub aura: iced_image::Handle,
    pub palette: CoverPaletteSamples,
}

impl LoadedCover {
    pub fn from_decoded(d: DecodedCover) -> Self {
        Self {
            sharp: iced_image::Handle::from_rgba(d.sharp_width, d.sharp_height, d.sharp_rgba),
            aura: iced_image::Handle::from_rgba(AURA_SIZE, AURA_SIZE, d.aura_rgba),
            palette: d.palette,
        }
    }
}

/// Bounded in-memory GPU texture and palette cache for cover art and account avatars.
#[derive(Debug, Default)]
pub struct ArtworkCache {
    entries: HashMap<String, LoadedCover>,
    order: VecDeque<String>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
}

impl ArtworkCache {
    pub fn get(&self, url: &str) -> Option<&LoadedCover> {
        self.entries.get(url)
    }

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

    /// Stores a decoded cover in RAM, evicting the oldest entry if the cache exceeds `MAX_RAM_COVERS`.
    pub fn insert_decoded(&mut self, url: String, decoded: DecodedCover) {
        self.in_flight.remove(&url);
        self.failed.remove(&url);
        if !self.entries.contains_key(&url) {
            while self.order.len() >= MAX_RAM_COVERS {
                if let Some(oldest) = self.order.pop_front() {
                    self.entries.remove(&oldest);
                }
            }
            self.order.push_back(url.clone());
        }
        self.entries.insert(url, LoadedCover::from_decoded(decoded));
    }

    pub fn mark_failed(&mut self, url: &str) {
        self.in_flight.remove(url);
        self.failed.insert(url.to_owned());
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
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

    let sharp_img = if img.width() > MAX_SHARP_EDGE || img.height() > MAX_SHARP_EDGE {
        img.resize(MAX_SHARP_EDGE, MAX_SHARP_EDGE, FilterType::Triangle)
    } else {
        img.clone()
    };
    let sharp_rgba = sharp_img.to_rgba8();
    let (sharp_width, sharp_height) = sharp_rgba.dimensions();

    let small = img
        .resize_exact(AURA_SIZE, AURA_SIZE, FilterType::Triangle)
        .to_rgba8();
    let small_raw = small.into_raw();
    let palette = sample_four_zone_palette(&small_raw, AURA_SIZE as usize, AURA_SIZE as usize);
    let aura_rgba = box_blur_rgba_3pass(&small_raw, AURA_SIZE as usize, AURA_SIZE as usize, AURA_BLUR_RADIUS);

    Ok(DecodedCover {
        sharp_width,
        sharp_height,
        sharp_rgba: sharp_rgba.into_raw(),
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

/// Fast 3-pass separable box blur approximating a Gaussian soft aura on a `64x64` RGBA buffer.
pub fn box_blur_rgba_3pass(src: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    if width == 0 || height == 0 || radius == 0 || src.len() < width * height * 4 {
        return src.to_vec();
    }
    let mut cur = src.to_vec();
    let mut tmp = vec![0u8; width * height * 4];
    for _ in 0..3 {
        box_blur_horizontal(&cur, &mut tmp, width, height, radius);
        box_blur_vertical(&tmp, &mut cur, width, height, radius);
    }
    for px in cur.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    cur
}

fn box_blur_horizontal(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    for y in 0..h {
        let row_off = y * w * 4;
        let mut sums = [0u32; 3];
        for dx in -(r as isize)..=(r as isize) {
            let sx = dx.clamp(0, (w - 1) as isize) as usize;
            let i = row_off + sx * 4;
            sums[0] += u32::from(src[i]);
            sums[1] += u32::from(src[i + 1]);
            sums[2] += u32::from(src[i + 2]);
        }
        for x in 0..w {
            let out = row_off + x * 4;
            dst[out] = (sums[0] / win) as u8;
            dst[out + 1] = (sums[1] / win) as u8;
            dst[out + 2] = (sums[2] / win) as u8;
            dst[out + 3] = 255;

            let rem_x = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize;
            let add_x = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize;
            let ri = row_off + rem_x * 4;
            let ai = row_off + add_x * 4;
            for c in 0..3 {
                sums[c] = sums[c] + u32::from(src[ai + c]) - u32::from(src[ri + c]);
            }
        }
    }
}

fn box_blur_vertical(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    for x in 0..w {
        let mut sums = [0u32; 3];
        for dy in -(r as isize)..=(r as isize) {
            let sy = dy.clamp(0, (h - 1) as isize) as usize;
            let i = (sy * w + x) * 4;
            sums[0] += u32::from(src[i]);
            sums[1] += u32::from(src[i + 1]);
            sums[2] += u32::from(src[i + 2]);
        }
        for y in 0..h {
            let out = (y * w + x) * 4;
            dst[out] = (sums[0] / win) as u8;
            dst[out + 1] = (sums[1] / win) as u8;
            dst[out + 2] = (sums[2] / win) as u8;
            dst[out + 3] = 255;

            let rem_y = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
            let add_y = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
            let ri = (rem_y * w + x) * 4;
            let ai = (add_y * w + x) * 4;
            for c in 0..3 {
                sums[c] = sums[c] + u32::from(src[ai + c]) - u32::from(src[ri + c]);
            }
        }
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
        return container(
            iced_image::Image::new(loaded.sharp.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Cover),
        )
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .clip(true)
        .style(move |_| container::Style {
            border: Border {
                radius: radius.into(),
                width: 1.0,
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
            },
            ..container::Style::default()
        })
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
        return iced_image::Image::new(loaded.sharp.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Cover)
            .into();
    }
    Canvas::new(ArtworkSwatchCanvas {
        samples: fallback,
        radius: 0.0,
    })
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
    fn upgrade_cover_url_hires_matches_22h_catalog_ts_hires_cover() {
        assert_eq!(MAX_SHARP_EDGE, 1080);
        assert_eq!(
            upgrade_cover_url_hires(
                "https://lh3.googleusercontent.com/a-/ALV-UjX=w120-h120-l90-rj",
                1080
            ),
            "https://lh3.googleusercontent.com/a-/ALV-UjX=w1080-h1080-l92-rj"
        );
        assert_eq!(
            upgrade_cover_url_hires(
                "https://yt3.ggpht.com/ytc/AIdro_k=s88-c-k-c0x00ffffff-no-rj",
                1080
            ),
            "https://yt3.ggpht.com/ytc/AIdro_k=w1080-h1080-l92-rj"
        );
        assert_eq!(
            upgrade_cover_url_hires("https://lh3.googleusercontent.com/rawcoverid", 1080),
            "https://lh3.googleusercontent.com/rawcoverid=w1080-h1080-l92-rj"
        );
        assert_eq!(
            upgrade_cover_url_hires("https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg?sqp=1", 1080),
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"
        );
        assert_eq!(
            upgrade_cover_url_hires("https://cdn.seaow.com/custom/cover.jpg", 1080),
            "https://cdn.seaow.com/custom/cover.jpg"
        );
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
    fn three_pass_box_blur_preserves_dimensions_and_smooths_edges() {
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let i = (y * 64 + x) * 4;
                let v = if x < 32 { 240 } else { 20 };
                rgba[i] = v;
                rgba[i + 1] = v;
                rgba[i + 2] = v;
                rgba[i + 3] = 255;
            }
        }
        let blurred = box_blur_rgba_3pass(&rgba, 64, 64, 6);
        assert_eq!(blurred.len(), 64 * 64 * 4);
        let mid_idx = (32 * 64 + 32) * 4;
        assert!((80..=180).contains(&blurred[mid_idx]));
        assert_eq!(blurred[mid_idx + 3], 255);
    }

    #[test]
    fn decode_cover_bytes_decodes_embedded_png_icon_cleanly() {
        const ICON_PNG: &[u8] = include_bytes!("../../../shell/icons/64x64.png");
        let decoded = decode_cover_bytes(ICON_PNG).expect("valid PNG should decode cleanly");
        assert_eq!(decoded.sharp_width, 64);
        assert_eq!(decoded.sharp_height, 64);
        assert_eq!(decoded.sharp_rgba.len(), 64 * 64 * 4);
        assert_eq!(decoded.aura_rgba.len(), 64 * 64 * 4);
    }
}
