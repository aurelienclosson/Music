//! On-demand, minimal-RAM artwork fetcher, confined disk cache (`cache/covers/`), and BGRA8
//! decoder with immediate post-upload CPU buffer release (`ImageCache::touch` residency) and
//! asynchronous precomputed `128x128` Sanctuary blurred cover aura.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::Duration;

use engine::library::fs_secure;
use engine::offline::seao::{is_allowed_cover_url, is_allowed_media_redirect};
use engine::runtime::SeaowRuntime;
use image::imageops::FilterType;
use mizu::platform::WakeupHandle;
use mizu::scene::{ImageCache, ImageData, ImageId};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::artwork_blur::{box_blur_rgba_3pass, smooth_aura, CoverPalette};

const MAX_COVER_BYTES: usize = 5 * 1024 * 1024;
const MAX_CONCURRENT_FETCHES: usize = 6;
const MAX_RETRIES_PER_URL: u8 = 2;
const COVER_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

/// Calibrated decode edge for sidebar thumbnails and track rows (`36 KiB` BGRA8).
pub const BUCKET_THUMB: u32 = 96;
/// Calibrated decode edge for editorial square cards (`100 KiB` BGRA8).
pub const BUCKET_CARD: u32 = 160;
/// Calibrated decode edge for Hero spotlight and Sanctuary cover (`784 KiB` BGRA8).
pub const BUCKET_HERO: u32 = 448;
/// Aspect-preserving HD decode width for Playlist / Album / Artist immersive banners (CPU pixels
/// freed immediately on GPU upload -> 0 permanent CPU RAM, zero blur/pixelation).
pub const BUCKET_BANNER: u32 = 1280;
/// Edge size of the precomputed blurred Sanctuary/Mini-Player ambient aura (`64 KiB` BGRA8).
pub const AURA_EDGE: u32 = 128;

/// Normalizes trimmed cover URLs (converting protocol-relative `//...` into `https://...`).
pub fn normalize_cover_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("//") {
        Some(format!("https:{trimmed}"))
    } else {
        Some(trimmed.to_owned())
    }
}

/// Decoded cover or ambient aura delivered back to the UI thread alongside its quantized palette.
#[derive(Debug)]
pub struct CoverLoadedEvent {
    pub cache_key: String,
    pub palette_key: String,
    pub image_id: ImageId,
    pub data: Option<ImageData>,
    pub palette: Option<CoverPalette>,
}

/// Manages bounded-concurrency cover fetches with confined disk caching (`Seaow/Music/cache/covers`).
pub struct CoverLoader {
    runtime: Option<Arc<SeaowRuntime>>,
    tokio_handle: Option<tokio::runtime::Handle>,
    cache_dir: PathBuf,
    tx: mpsc::Sender<CoverLoadedEvent>,
    wakeup: WakeupHandle,
    semaphore: Arc<Semaphore>,
    in_flight: HashSet<String>,
    failures: HashMap<String, u8>,
}

impl CoverLoader {
    pub fn new(
        runtime: Option<Arc<SeaowRuntime>>,
        tokio_handle: Option<tokio::runtime::Handle>,
        cache_dir: PathBuf,
        tx: mpsc::Sender<CoverLoadedEvent>,
        wakeup: WakeupHandle,
    ) -> Self {
        Self {
            runtime,
            tokio_handle,
            cache_dir,
            tx,
            wakeup,
            semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_FETCHES)),
            in_flight: HashSet::new(),
            failures: HashMap::new(),
        }
    }

    pub fn set_wakeup(&mut self, wakeup: WakeupHandle) {
        self.wakeup = wakeup;
    }

    /// Stops scheduling new background cover fetches during application shutdown.
    pub fn shutdown(&mut self) {
        self.tokio_handle = None;
        self.in_flight.clear();
    }

    /// Computes the canonical [`ImageId`] for `(url, bucket_px)` so distinct source FIFE sizing
    /// suffixes for the same artwork share a single cached entry per bucket.
    pub fn key_and_id(url: &str, bucket_px: u32) -> (String, ImageId) {
        let canonical = upgrade_cover_url(url, bucket_px);
        let key = if bucket_px >= BUCKET_BANNER {
            format!("banner2:{bucket_px}:{canonical}")
        } else {
            format!("{bucket_px}:{canonical}")
        };
        let id = ImageId::from_key(&key);
        (key, id)
    }

    /// Canonical palette cache key shared across all size buckets of the same cover artwork.
    pub fn palette_key(url: &str) -> Option<String> {
        let normalized = normalize_cover_url(url)?;
        Some(upgrade_cover_url(&normalized, BUCKET_THUMB))
    }

    /// Computes the canonical [`ImageId`] for the precomputed blurred ambient aura of `url`.
    pub fn aura_key_and_id(url: &str) -> (String, ImageId) {
        let canonical = upgrade_cover_url(url, BUCKET_THUMB);
        let key = format!("aura:{canonical}");
        let id = ImageId::from_key(&key);
        (key, id)
    }

    /// Looks up `(url, bucket_px)` in `cache` using GPU-aware residency (`cache.touch`), reusing
    /// any strictly higher-resolution cached bucket or showing a lower-res progressive preview.
    pub fn resolve_or_request(
        &mut self,
        cache: &mut ImageCache,
        url: Option<&str>,
        bucket_px: u32,
    ) -> Option<ImageId> {
        let normalized = normalize_cover_url(url?)?;
        if !is_allowed_cover_url(&normalized) {
            return None;
        }
        let (key, id) = Self::key_and_id(&normalized, bucket_px);
        if cache.touch(id) {
            return Some(id);
        }
        if bucket_px != BUCKET_BANNER {
            for alt in [BUCKET_HERO, BUCKET_CARD, BUCKET_THUMB] {
                if alt > bucket_px {
                    let (_, alt_id) = Self::key_and_id(&normalized, alt);
                    if cache.touch(alt_id) {
                        return Some(alt_id);
                    }
                }
            }
        }
        self.enqueue(normalized.clone(), key, id, bucket_px, false);
        for alt in [BUCKET_HERO, BUCKET_CARD, BUCKET_THUMB] {
            if alt < bucket_px {
                let (_, alt_id) = Self::key_and_id(&normalized, alt);
                if cache.touch(alt_id) {
                    return Some(alt_id);
                }
            }
        }
        None
    }

    /// Resolves (or asynchronously computes) the precomputed `128x128` blurred ambient cover aura
    /// used behind the Sanctuary Expanded Player and Mini-Player.
    pub fn resolve_aura_or_request(
        &mut self,
        cache: &mut ImageCache,
        url: Option<&str>,
    ) -> Option<ImageId> {
        let normalized = normalize_cover_url(url?)?;
        if !is_allowed_cover_url(&normalized) {
            return None;
        }
        let (key, id) = Self::aura_key_and_id(&normalized);
        if cache.touch(id) {
            return Some(id);
        }
        self.enqueue(normalized, key, id, BUCKET_THUMB, true);
        None
    }

    /// Records completion of a fetch so failed entries retry once before stopping cleanly.
    pub fn note_finished(&mut self, cache_key: &str, ok: bool) {
        self.in_flight.remove(cache_key);
        if ok {
            self.failures.remove(cache_key);
        } else {
            let count = self.failures.entry(cache_key.to_owned()).or_insert(0);
            *count = count.saturating_add(1);
        }
    }

    fn enqueue(
        &mut self,
        url: String,
        cache_key: String,
        image_id: ImageId,
        bucket_px: u32,
        is_aura: bool,
    ) {
        if self.in_flight.contains(&cache_key) {
            return;
        }
        if self.failures.get(&cache_key).copied().unwrap_or(0) >= MAX_RETRIES_PER_URL {
            return;
        }
        let Some(handle) = self.tokio_handle.clone() else {
            return;
        };
        self.in_flight.insert(cache_key.clone());

        let runtime = self.runtime.clone();
        let cache_dir = self.cache_dir.clone();
        let tx = self.tx.clone();
        let wakeup = self.wakeup.clone();
        let sem = Arc::clone(&self.semaphore);
        let palette_key = upgrade_cover_url(&url, BUCKET_THUMB);

        handle.spawn(async move {
            let _permit = sem.acquire_owned().await.ok();
            let (decoded, palette) = if is_aura {
                fetch_and_decode_aura(url, runtime, cache_dir).await
            } else {
                fetch_and_decode(url, bucket_px, runtime, cache_dir).await
            };
            let _ = tx.send(CoverLoadedEvent {
                cache_key,
                palette_key,
                image_id,
                data: decoded,
                palette,
            });
            wakeup.wake();
        });
    }
}

fn cover_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 4 {
                return attempt.error("too many cover redirects");
            }
            if is_allowed_media_redirect(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("redirect host outside cover allowlist")
            }
        });
        reqwest::Client::builder()
            .user_agent(COVER_USER_AGENT)
            .https_only(true)
            .redirect(redirect_policy)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn is_google_artwork_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "googleusercontent.com"
        || h.ends_with(".googleusercontent.com")
        || h == "ggpht.com"
        || h.ends_with(".ggpht.com")
}

fn is_yt3_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "yt3.ggpht.com" || h == "yt3.googleusercontent.com"
}

fn is_ytimg_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "ytimg.com" || h.ends_with(".ytimg.com")
}

fn is_google_avatar_path(path: &str) -> bool {
    path.starts_with("/a/")
        || path.starts_with("/a-/")
        || path.starts_with("/yti/")
        || path.starts_with("/ytc/")
        || path.starts_with("/ogw/")
}

fn is_playlist_mosaic_path(path: &str) -> bool {
    path.starts_with("/pl_c/")
}

fn has_static_image_extension(path: &str) -> bool {
    let Some((_, ext)) = path.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "svg"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GoogleSuffixKind {
    WidthHeight,
    Square,
    SquareCrop,
}

fn strip_ascii_digits(s: &str) -> Option<&str> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    (n > 0).then(|| &s[n..])
}

fn find_google_size_suffix(path: &str) -> Option<(usize, GoogleSuffixKind)> {
    let seg_start = path.rfind('/').map(|i| i + 1).unwrap_or(0);
    let rel_eq = path[seg_start..].rfind('=')?;
    let eq_idx = seg_start + rel_eq;
    let tail = &path[eq_idx + 1..];
    let mut chars = tail.chars();
    let lead = chars.next()?.to_ascii_lowercase();
    let after = chars.as_str();
    let (rest, kind) = match lead {
        'w' => {
            let after_w = strip_ascii_digits(after)?;
            let rest = if after_w.len() >= 2 && after_w[..2].eq_ignore_ascii_case("-h") {
                strip_ascii_digits(&after_w[2..])?
            } else {
                after_w
            };
            (rest, GoogleSuffixKind::WidthHeight)
        }
        's' => {
            let rest = strip_ascii_digits(after)?;
            let has_crop = rest
                .split('-')
                .skip(1)
                .any(|tok| tok.eq_ignore_ascii_case("c"));
            let kind = if has_crop {
                GoogleSuffixKind::SquareCrop
            } else {
                GoogleSuffixKind::Square
            };
            (rest, kind)
        }
        _ => return None,
    };
    (rest.is_empty() || rest.starts_with('-')).then_some((eq_idx, kind))
}

/// Upgrades a Google/YouTube cover URL cleanly for `bucket_px`.
pub fn upgrade_cover_url(url: &str, bucket_px: u32) -> String {
    let Some(normalized) = normalize_cover_url(url) else {
        return String::new();
    };
    let is_banner = bucket_px >= BUCKET_BANNER;
    let dim = bucket_px.clamp(BUCKET_THUMB, BUCKET_BANNER);
    let Ok(mut parsed) = reqwest::Url::parse(&normalized) else {
        return normalized;
    };
    let Some(host) = parsed.host_str().map(str::to_owned) else {
        return normalized;
    };
    if is_google_artwork_host(&host) {
        if parsed.query().is_some() {
            return normalized;
        }
        let path = parsed.path().to_owned();
        let is_avatar = is_google_avatar_path(&path);
        let is_mosaic_host = is_yt3_host(&host) || is_playlist_mosaic_path(&path);
        if let Some((eq_idx, kind)) = find_google_size_suffix(&path) {
            let suffix = if is_avatar || kind == GoogleSuffixKind::SquareCrop {
                format!("=s{dim}-c")
            } else if kind == GoogleSuffixKind::Square && is_mosaic_host {
                format!("=s{dim}")
            } else if is_banner {
                format!("=w{dim}-l90-rj")
            } else {
                format!("=w{dim}-h{dim}-l90-rj")
            };
            let mut next = String::with_capacity(eq_idx + suffix.len());
            next.push_str(&path[..eq_idx]);
            next.push_str(&suffix);
            parsed.set_path(&next);
            return parsed.to_string();
        }
        if !path.contains('=')
            && path.len() > 1
            && !path.ends_with('/')
            && !has_static_image_extension(&path)
        {
            let suffix = if is_avatar {
                format!("=s{dim}-c")
            } else if is_mosaic_host {
                format!("=s{dim}")
            } else if is_banner {
                format!("=w{dim}-l90-rj")
            } else {
                format!("=w{dim}-h{dim}-l90-rj")
            };
            parsed.set_path(&format!("{path}{suffix}"));
            return parsed.to_string();
        }
        return parsed.to_string();
    }
    if is_ytimg_host(&host) {
        if host.eq_ignore_ascii_case("i9.ytimg.com") && parsed.query().is_some() {
            return normalized;
        }
        let path = parsed.path().to_owned();
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        if parts.len() == 3
            && (parts[0].eq_ignore_ascii_case("vi") || parts[0].eq_ignore_ascii_case("vi_webp"))
            && !parts[1].is_empty()
        {
            if let Some((stem, ext)) = parts[2].rsplit_once('.') {
                if (stem.eq_ignore_ascii_case("default") || stem.eq_ignore_ascii_case("mqdefault"))
                    && (ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("webp"))
                {
                    parsed.set_path(&format!("/{}/{}/hqdefault.{ext}", parts[0], parts[1]));
                    parsed.set_query(None);
                    return parsed.to_string();
                }
            }
        }
    }
    normalized
}

async fn load_raw_cover_bytes(
    url: &str,
    bucket_px: u32,
    runtime: Option<Arc<SeaowRuntime>>,
    cache_dir: &Path,
) -> Option<Vec<u8>> {
    let upgraded = upgrade_cover_url(url, bucket_px);
    if let Some((bytes, _mime)) = runtime.as_ref().and_then(|rt| rt.read_offline_cover(url).ok()) {
        return Some(bytes);
    }
    let covers_dir = cache_dir.join("covers");
    let disk_path = covers_dir.join(format!("{}.img", sha256_hex(upgraded.as_bytes())));
    if let Ok(cached) = fs::read(&disk_path) {
        if !cached.is_empty() {
            return Some(cached);
        }
        let _ = fs::remove_file(&disk_path);
    }
    let downloaded = download_with_fallback(url, &upgraded).await?;
    save_disk_cache(&covers_dir, &disk_path, &downloaded);
    Some(downloaded)
}

async fn fetch_and_decode(
    url: String,
    bucket_px: u32,
    runtime: Option<Arc<SeaowRuntime>>,
    cache_dir: PathBuf,
) -> (Option<ImageData>, Option<CoverPalette>) {
    let Some(raw) = load_raw_cover_bytes(&url, bucket_px, runtime, &cache_dir).await else {
        return (None, None);
    };
    tokio::task::spawn_blocking(move || {
        if bucket_px >= BUCKET_BANNER {
            decode_banner_bgra_with_palette(&raw)
        } else {
            decode_square_bgra_with_palette(&raw, bucket_px)
        }
    })
    .await
    .unwrap_or((None, None))
}

async fn fetch_and_decode_aura(
    url: String,
    runtime: Option<Arc<SeaowRuntime>>,
    cache_dir: PathBuf,
) -> (Option<ImageData>, Option<CoverPalette>) {
    let Some(raw) = load_raw_cover_bytes(&url, BUCKET_THUMB, runtime, &cache_dir).await else {
        return (None, None);
    };
    tokio::task::spawn_blocking(move || decode_blurred_aura_with_palette(&raw))
        .await
        .unwrap_or((None, None))
}

async fn download_with_fallback(original: &str, upgraded: &str) -> Option<Vec<u8>> {
    if upgraded != original && is_allowed_cover_url(upgraded) {
        if let Some(bytes) = download_once(upgraded).await {
            return Some(bytes);
        }
    }
    download_once(original).await
}

async fn download_once(url: &str) -> Option<Vec<u8>> {
    let resp = cover_http_client().get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    if resp.content_length().is_some_and(|n| n as usize > MAX_COVER_BYTES) {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_COVER_BYTES {
        return None;
    }
    Some(bytes.to_vec())
}

fn save_disk_cache(dir: &Path, path: &Path, bytes: &[u8]) {
    if fs_secure::ensure_private_dir(dir).is_ok() {
        let _ = fs_secure::write_private_atomic(path, bytes);
    }
}

fn crop_square_image(bytes: &[u8]) -> Option<image::DynamicImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let (mut x0, mut y0, mut w, mut h) = (0u32, 0u32, img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    if w > 8 && h > 8 && w != h {
        let luma = img.to_luma8();
        let row_dark = |y: u32| (0..w).step_by(4).all(|x| luma.get_pixel(x, y).0[0] < 18);
        while h > w / 2 && row_dark(y0) && row_dark(y0 + h - 1) {
            y0 += 1;
            h -= 2;
        }
    }
    if w > h {
        x0 += (w - h) / 2;
        w = h;
    } else if h > w {
        y0 += (h - w) / 2;
        h = w;
    }
    Some(if x0 == 0 && y0 == 0 && w == img.width() && h == img.height() {
        img
    } else {
        img.crop_imm(x0, y0, w, h)
    })
}

/// Decodes an aspect-preserving HD banner (`<= 1280x960`), cleanly Lanczos3-upscaling and
/// subtly sharpening low-resolution artwork so wide and square banners stay razor-sharp.
pub fn decode_banner_bgra_with_palette(
    bytes: &[u8],
) -> (Option<ImageData>, Option<CoverPalette>) {
    let Ok(img) = image::load_from_memory(bytes) else {
        return (None, None);
    };
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return (None, None);
    }
    let sample16 = img.resize_exact(16, 16, FilterType::Triangle).to_rgba8();
    let palette = CoverPalette::extract_from_rgba(&sample16, 16, 16, 28.0);

    let (max_w, max_h) = (BUCKET_BANNER, 960u32);
    let min_long_edge = 1024u32;
    let long_edge = w.max(h);
    let processed = if w > max_w || h > max_h {
        let scale = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
        let tw = ((w as f32 * scale).round() as u32).max(1);
        let th = ((h as f32 * scale).round() as u32).max(1);
        img.resize_exact(tw, th, FilterType::Lanczos3)
    } else if long_edge < min_long_edge {
        let scale = (min_long_edge as f32 / long_edge as f32)
            .min(max_w as f32 / w as f32)
            .min(max_h as f32 / h as f32)
            .min(2.6);
        let tw = ((w as f32 * scale).round() as u32).clamp(1, max_w);
        let th = ((h as f32 * scale).round() as u32).clamp(1, max_h);
        let up = img.resize_exact(tw, th, FilterType::Lanczos3);
        // Subtle perceptual clarity enhancement prevents soft/blurry upscaled covers.
        image::DynamicImage::ImageRgba8(image::imageops::unsharpen(&up.to_rgba8(), 0.75, 2))
    } else {
        img
    };
    let rgba = processed.to_rgba8();
    let (rw, rh) = rgba.dimensions();
    (ImageData::from_rgba8_as_bgra_premul(rw, rh, &rgba), Some(palette))
}

/// Decodes raw JPEG/PNG/WebP bytes, trims letterbox bars, center-crops square, resizes to
/// `<= max_edge`, and converts to premultiplied BGRA8 alongside a `16x16` atmospheric palette.
pub fn decode_square_bgra_with_palette(
    bytes: &[u8],
    max_edge: u32,
) -> (Option<ImageData>, Option<CoverPalette>) {
    let Some(cropped) = crop_square_image(bytes) else {
        return (None, None);
    };
    let sample16 = cropped.resize_exact(16, 16, FilterType::Triangle).to_rgba8();
    let palette = CoverPalette::extract_from_rgba(&sample16, 16, 16, 28.0);
    let target = max_edge.clamp(32, BUCKET_HERO);
    let resized = if cropped.width() > target {
        cropped.resize_exact(target, target, FilterType::Triangle)
    } else {
        cropped
    };
    let rgba = resized.to_rgba8();
    let (rw, rh) = rgba.dimensions();
    (ImageData::from_rgba8_as_bgra_premul(rw, rh, &rgba), Some(palette))
}

/// Decodes raw JPEG/PNG/WebP bytes into premultiplied BGRA8.
#[cfg_attr(not(test), allow(dead_code))]
pub fn decode_square_bgra(bytes: &[u8], max_edge: u32) -> Option<ImageData> {
    decode_square_bgra_with_palette(bytes, max_edge).0
}

/// Decodes a raw cover into a soft `128x128` blurred aura alongside its quantized `CoverPalette`.
pub fn decode_blurred_aura_with_palette(bytes: &[u8]) -> (Option<ImageData>, Option<CoverPalette>) {
    let Some(cropped) = crop_square_image(bytes) else {
        return (None, None);
    };
    let sample16 = cropped.resize_exact(16, 16, FilterType::Triangle).to_rgba8();
    let palette = CoverPalette::extract_from_rgba(&sample16, 16, 16, 28.0);
    let small = cropped
        .resize_exact(64, 64, FilterType::Triangle)
        .to_rgba8()
        .into_raw();
    let blurred = box_blur_rgba_3pass(&small, 64, 64, 8);
    let aura_rgba = smooth_aura(blurred, 64, AURA_EDGE);
    (
        ImageData::from_rgba8_as_bgra_premul(AURA_EDGE, AURA_EDGE, &aura_rgba),
        Some(palette),
    )
}

/// Decodes a raw cover into a soft `128x128` 3-pass blurred, dithered BGRA8 ambient aura.
#[cfg_attr(not(test), allow(dead_code))]
pub fn decode_blurred_aura_bgra(bytes: &[u8]) -> Option<ImageData> {
    decode_blurred_aura_with_palette(bytes).0
}

#[cfg(test)]
#[path = "covers_tests.rs"]
mod tests;
