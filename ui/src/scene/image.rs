//! Bounded-RAM image buffer representation and LRU image cache with backend eviction tracking
//! and immediate post-upload CPU buffer release.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Stable caller-assigned identifier for a decoded raster image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageId(pub u64);

impl ImageId {
    /// Derives a deterministic 64-bit FNV-1a ID from an arbitrary cache key (e.g. a cover URL).
    pub fn from_key(key: &str) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in key.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Self(h)
    }
}

/// Memory layout of raw decoded image pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// Straight-alpha 8-bit RGBA (`[R, G, B, A]`).
    Rgba8,
    /// Premultiplied-alpha 8-bit BGRA (`[B, G, R, A]`), native to Direct2D / Cairo / CoreGraphics.
    Bgra8Premul,
}

/// Immutable decoded bitmap data stored temporarily inside [`ImageCache`] until GPU upload.
#[derive(Debug, Clone)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub pixels: Arc<[u8]>,
}

impl ImageData {
    /// Creates an [`ImageData`] from straight-alpha RGBA8 bytes, converting once to
    /// premultiplied BGRA8 so GPU/Cairo uploads are zero-copy.
    pub fn from_rgba8_as_bgra_premul(width: u32, height: u32, rgba: &[u8]) -> Option<Self> {
        let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        if rgba.len() != expected || width == 0 || height == 0 {
            return None;
        }
        let mut bgra = vec![0u8; expected];
        let (src_chunks, _) = rgba.as_chunks::<4>();
        let (dst_chunks, _) = bgra.as_chunks_mut::<4>();
        for (src, dst) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
            let a = u16::from(src[3]);
            if a == 255 {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = 255;
            } else if a == 0 {
                dst.fill(0);
            } else {
                dst[0] = ((u16::from(src[2]) * a + 127) / 255) as u8;
                dst[1] = ((u16::from(src[1]) * a + 127) / 255) as u8;
                dst[2] = ((u16::from(src[0]) * a + 127) / 255) as u8;
                dst[3] = src[3];
            }
        }
        Some(Self {
            width,
            height,
            format: PixelFormat::Bgra8Premul,
            pixels: Arc::from(bgra),
        })
    }

    /// Creates an [`ImageData`] from raw premultiplied BGRA8 bytes.
    pub fn from_bgra8_premul(width: u32, height: u32, bgra: Vec<u8>) -> Option<Self> {
        let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        if bgra.len() != expected || width == 0 || height == 0 {
            return None;
        }
        Some(Self {
            width,
            height,
            format: PixelFormat::Bgra8Premul,
            pixels: Arc::from(bgra),
        })
    }

    #[inline]
    pub fn byte_len(&self) -> usize {
        self.pixels.len()
    }
}

/// How an image is fitted into its destination rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageFit {
    /// Preserves aspect ratio while filling the entire target rectangle (center-cropped).
    #[default]
    Cover,
    /// Preserves aspect ratio inside the target rectangle without cropping.
    Contain,
    /// Stretches to fill the target rectangle.
    Fill,
}

#[derive(Debug)]
struct CacheEntry {
    width: u32,
    height: u32,
    byte_len: usize,
    /// Held in CPU RAM only until the GPU backend uploads it via [`ImageCache::drain_sync_release_cpu`].
    cpu_data: Option<ImageData>,
}

/// Strictly bounded LRU image cache tracking GPU uploads, evictions, and post-upload CPU release.
#[derive(Debug)]
pub struct ImageCache {
    entries: HashMap<ImageId, CacheEntry>,
    order: VecDeque<ImageId>,
    total_bytes: usize,
    cpu_bytes: usize,
    max_bytes: usize,
    max_entries: usize,
    pending_uploads: Vec<ImageId>,
    pending_evictions: Vec<ImageId>,
}

impl ImageCache {
    /// Creates a bounded cache capped at `max_bytes` GPU/logical RAM and `max_entries` items.
    pub fn new(max_bytes: usize, max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            total_bytes: 0,
            cpu_bytes: 0,
            max_bytes: max_bytes.max(64 * 1024),
            max_entries: max_entries.max(1),
            pending_uploads: Vec::new(),
            pending_evictions: Vec::new(),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Logical texture memory accounted by the LRU budget (CPU + GPU resident textures).
    #[inline]
    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Bytes currently retained in host CPU RAM (drops to `0` immediately after GPU upload).
    #[inline]
    pub fn cpu_bytes(&self) -> usize {
        self.cpu_bytes
    }

    #[inline]
    pub fn contains(&self, id: ImageId) -> bool {
        self.entries.contains_key(&id)
    }

    /// Returns the decoded pixel dimensions `(width, height)` for `id`, preserved even after
    /// CPU pixels are released post-GPU-upload so banners adapt cleanly to image aspect ratio.
    #[inline]
    pub fn dimensions(&self, id: ImageId) -> Option<(u32, u32)> {
        self.entries.get(&id).map(|e| (e.width, e.height))
    }

    /// Refreshes LRU recency for `id` and returns `true` if resident (on CPU or GPU).
    pub fn touch(&mut self, id: ImageId) -> bool {
        if self.entries.contains_key(&id) {
            self.order.retain(|existing| *existing != id);
            self.order.push_back(id);
            true
        } else {
            false
        }
    }

    /// Looks up CPU pixels for `id` and refreshes its LRU recency.
    pub fn get_touch(&mut self, id: ImageId) -> Option<&ImageData> {
        if self.entries.contains_key(&id) {
            self.order.retain(|existing| *existing != id);
            self.order.push_back(id);
            self.entries.get(&id).and_then(|e| e.cpu_data.as_ref())
        } else {
            None
        }
    }

    /// Looks up CPU pixels for `id` without mutating LRU order.
    #[inline]
    pub fn peek(&self, id: ImageId) -> Option<&ImageData> {
        self.entries.get(&id).and_then(|e| e.cpu_data.as_ref())
    }

    /// Inserts or replaces an image, evicting oldest entries until both caps are satisfied.
    pub fn insert(&mut self, id: ImageId, data: ImageData) {
        if let Some(prev) = self.entries.remove(&id) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.byte_len);
            if let Some(cpu) = prev.cpu_data {
                self.cpu_bytes = self.cpu_bytes.saturating_sub(cpu.byte_len());
            }
            self.order.retain(|k| *k != id);
        }
        let added = data.byte_len();
        let width = data.width;
        let height = data.height;
        self.total_bytes = self.total_bytes.saturating_add(added);
        self.cpu_bytes = self.cpu_bytes.saturating_add(added);
        self.entries.insert(
            id,
            CacheEntry {
                width,
                height,
                byte_len: added,
                cpu_data: Some(data),
            },
        );
        self.order.push_back(id);
        self.pending_evictions.retain(|ev| *ev != id);
        if !self.pending_uploads.contains(&id) {
            self.pending_uploads.push(id);
        }

        while (self.entries.len() > self.max_entries || self.total_bytes > self.max_bytes)
            && self.entries.len() > 1
        {
            if let Some(oldest) = self.order.pop_front() {
                if let Some(removed) = self.entries.remove(&oldest) {
                    self.total_bytes = self.total_bytes.saturating_sub(removed.byte_len);
                    if let Some(cpu) = removed.cpu_data {
                        self.cpu_bytes = self.cpu_bytes.saturating_sub(cpu.byte_len());
                    }
                    self.pending_uploads.retain(|up| *up != oldest);
                    self.pending_evictions.push(oldest);
                }
            } else {
                break;
            }
        }
    }

    /// Removes a specific image and schedules GPU backend eviction.
    pub fn remove(&mut self, id: ImageId) -> bool {
        if let Some(removed) = self.entries.remove(&id) {
            self.total_bytes = self.total_bytes.saturating_sub(removed.byte_len);
            if let Some(cpu) = removed.cpu_data {
                self.cpu_bytes = self.cpu_bytes.saturating_sub(cpu.byte_len());
            }
            self.order.retain(|k| *k != id);
            self.pending_uploads.retain(|up| *up != id);
            self.pending_evictions.push(id);
            true
        } else {
            false
        }
    }

    /// Clears all cached images and schedules GPU backend evictions.
    pub fn clear(&mut self) {
        for id in self.entries.keys().copied() {
            self.pending_evictions.push(id);
        }
        self.entries.clear();
        self.order.clear();
        self.total_bytes = 0;
        self.cpu_bytes = 0;
        self.pending_uploads.clear();
    }

    /// Drops GPU-only entries (whose CPU buffers were already freed) after a GPU device reset
    /// (`DXGI_ERROR_DEVICE_REMOVED`) so the application's disk-backed cover loader transparently
    /// re-decodes visible covers from `cache/covers/` without holding CPU duplicates during normal
    /// playback. Returns any entries that still retain CPU pixels for immediate re-upload.
    pub fn recover_after_device_loss(&mut self) -> Vec<(ImageId, ImageData)> {
        let mut retained = Vec::new();
        let mut drop_ids = Vec::new();
        for (&id, entry) in &self.entries {
            if let Some(ref data) = entry.cpu_data {
                retained.push((id, data.clone()));
            } else {
                drop_ids.push(id);
            }
        }
        for id in drop_ids {
            if let Some(removed) = self.entries.remove(&id) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.byte_len);
            }
            self.order.retain(|k| *k != id);
        }
        self.pending_evictions.clear();
        self.pending_uploads.clear();
        retained
    }

    /// Iterates all currently cached entries that still hold CPU pixels.
    pub fn iter_entries(&self) -> impl Iterator<Item = (ImageId, &ImageData)> {
        self.entries
            .iter()
            .filter_map(|(&id, entry)| entry.cpu_data.as_ref().map(|d| (id, d)))
    }

    /// Drains pending evictions and uploads while keeping CPU pixel buffers retained (headless).
    pub fn drain_sync(&mut self) -> (Vec<ImageId>, Vec<(ImageId, ImageData)>) {
        let evictions = std::mem::take(&mut self.pending_evictions);
        let upload_ids = std::mem::take(&mut self.pending_uploads);
        let uploads = upload_ids
            .into_iter()
            .filter_map(|id| {
                self.entries
                    .get(&id)
                    .and_then(|e| e.cpu_data.clone())
                    .map(|d| (id, d))
            })
            .collect();
        (evictions, uploads)
    }

    /// Drains pending evictions and uploads, **immediately releasing** each uploaded entry's CPU
    /// BGRA buffer once ownership transfers to the caller for GPU upload (`ID2D1Bitmap1` / Cairo).
    pub fn drain_sync_release_cpu(&mut self) -> (Vec<ImageId>, Vec<(ImageId, ImageData)>) {
        let evictions = std::mem::take(&mut self.pending_evictions);
        let upload_ids = std::mem::take(&mut self.pending_uploads);
        let mut uploads = Vec::with_capacity(upload_ids.len());
        for id in upload_ids {
            if let Some(entry) = self.entries.get_mut(&id) {
                if let Some(data) = entry.cpu_data.take() {
                    self.cpu_bytes = self.cpu_bytes.saturating_sub(data.byte_len());
                    uploads.push((id, data));
                }
            }
        }
        (evictions, uploads)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_cache_enforces_byte_and_entry_limits_with_lru_eviction() {
        let mut cache = ImageCache::new(128 * 1024, 4);
        let make = |val: u8| {
            let rgba = vec![val; 64 * 64 * 4]; // 16 KiB each
            ImageData::from_rgba8_as_bgra_premul(64, 64, &rgba).unwrap()
        };
        for i in 0..8u64 {
            cache.insert(ImageId(i), make(i as u8));
            assert!(cache.len() <= 4);
            assert!(cache.total_bytes() <= 128 * 1024);
        }
        assert!(!cache.contains(ImageId(0)));
        assert!(cache.contains(ImageId(7)));

        let (evictions, uploads) = cache.drain_sync();
        assert_eq!(evictions.len(), 4);
        assert_eq!(uploads.len(), 4);
    }

    #[test]
    fn drain_sync_release_cpu_frees_host_buffers_while_preserving_gpu_residency_and_device_loss_recovery() {
        let mut cache = ImageCache::new(256 * 1024, 8);
        let rgba = vec![120u8; 64 * 64 * 4]; // 16 KiB
        let img = ImageData::from_rgba8_as_bgra_premul(64, 64, &rgba).unwrap();
        cache.insert(ImageId(42), img);
        assert_eq!(cache.cpu_bytes(), 16 * 1024);
        assert_eq!(cache.total_bytes(), 16 * 1024);

        let (ev, up) = cache.drain_sync_release_cpu();
        assert!(ev.is_empty());
        assert_eq!(up.len(), 1);
        assert_eq!(cache.cpu_bytes(), 0, "CPU BGRA buffer must be released immediately");
        assert!(cache.touch(ImageId(42)), "GPU residency metadata must stay tracked");
        assert_eq!(cache.total_bytes(), 16 * 1024);

        // Simulated GPU device loss invalidates GPU-only entries so covers reload from disk cache.
        let retained = cache.recover_after_device_loss();
        assert!(retained.is_empty());
        assert!(!cache.contains(ImageId(42)));
        assert_eq!(cache.total_bytes(), 0);
    }

    #[test]
    fn rgba_to_bgra_premul_converts_alpha_and_channels_accurately() {
        let rgba = [200u8, 100, 50, 128, 10, 20, 30, 255];
        let img = ImageData::from_rgba8_as_bgra_premul(2, 1, &rgba).unwrap();
        assert_eq!(img.format, PixelFormat::Bgra8Premul);
        assert_eq!(&img.pixels[4..8], &[30, 20, 10, 255]);
        assert_eq!(img.pixels[0], 25);
        assert_eq!(img.pixels[1], 50);
        assert_eq!(img.pixels[2], 100);
        assert_eq!(img.pixels[3], 128);
    }
}
