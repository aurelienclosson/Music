//! Unit tests for YouTube Music cover URL normalization, FIFE/mosaic upgrading, calibrated
//! `96px/160px/448px` buckets, post-GPU-upload CPU buffer release residency, and BGRA8 decoding.

use std::io::Cursor;

use image::{ImageFormat, Rgba, RgbaImage};
use mizu::scene::PixelFormat;

use super::*;

#[test]
fn upgrade_cover_url_handles_lh3_fife_and_google_avatars() {
    assert_eq!(
        upgrade_cover_url(
            "https://lh3.googleusercontent.com/a-/ALV-UjX=s96-c",
            BUCKET_THUMB
        ),
        "https://lh3.googleusercontent.com/a-/ALV-UjX=s96-c"
    );
    assert_eq!(
        upgrade_cover_url(
            "https://lh3.googleusercontent.com/ogw/AF2bZ=s32-c-mo",
            BUCKET_THUMB
        ),
        "https://lh3.googleusercontent.com/ogw/AF2bZ=s96-c"
    );
    assert_eq!(
        upgrade_cover_url(
            "https://lh3.googleusercontent.com/coverHash=w120-h120-l90-rj",
            BUCKET_CARD
        ),
        "https://lh3.googleusercontent.com/coverHash=w160-h160-l90-rj"
    );
    assert_eq!(
        upgrade_cover_url(
            "https://lh3.googleusercontent.com/coverHash=w60-h60-p-l90-rj",
            BUCKET_HERO
        ),
        "https://lh3.googleusercontent.com/coverHash=w448-h448-l90-rj"
    );
    assert_eq!(
        upgrade_cover_url("https://lh3.googleusercontent.com/bareHash", BUCKET_CARD),
        "https://lh3.googleusercontent.com/bareHash=w160-h160-l90-rj"
    );
    assert_eq!(
        upgrade_cover_url(
            "https://lh3.googleusercontent.com/art@2x.png",
            BUCKET_CARD
        ),
        "https://lh3.googleusercontent.com/art@2x.png"
    );
    assert_eq!(
        upgrade_cover_url(
            "//lh3.googleusercontent.com/coverHash=w120-h120-l90-rj",
            BUCKET_CARD
        ),
        "https://lh3.googleusercontent.com/coverHash=w160-h160-l90-rj"
    );
    assert_eq!(
        upgrade_cover_url(
            "https://lh3.googleusercontent.com/abc/def/s120-c/photo.jpg",
            BUCKET_THUMB
        ),
        "https://lh3.googleusercontent.com/abc/def/s120-c/photo.jpg"
    );
}

#[test]
fn upgrade_cover_url_handles_yt3_mosaics_channel_avatars_and_signed_queries() {
    assert_eq!(
        upgrade_cover_url(
            "https://yt3.ggpht.com/ytc/AIdro_k123=s96-c-k-c0x00ffffff-no-rj",
            BUCKET_THUMB
        ),
        "https://yt3.ggpht.com/ytc/AIdro_k123=s96-c"
    );
    assert_eq!(
        upgrade_cover_url(
            "https://yt3.ggpht.com/ChAnNeLId=s176-c-k-c0x00ffffff-no-rj",
            BUCKET_CARD
        ),
        "https://yt3.ggpht.com/ChAnNeLId=s160-c"
    );
    assert_eq!(
        upgrade_cover_url("https://yt3.ggpht.com/pl_c/Mosaic4Tile=s192", BUCKET_CARD),
        "https://yt3.ggpht.com/pl_c/Mosaic4Tile=s160"
    );
    assert_eq!(
        upgrade_cover_url(
            "https://yt3.googleusercontent.com/Mosaic4Tile=s192",
            BUCKET_HERO
        ),
        "https://yt3.googleusercontent.com/Mosaic4Tile=s448"
    );
    let signed_mosaic = "https://yt3.ggpht.com/Mosaic=s192?sqp=-oaymwEW&rs=AOn4CLAbc";
    assert_eq!(upgrade_cover_url(signed_mosaic, BUCKET_CARD), signed_mosaic);
}

#[test]
fn upgrade_cover_url_handles_ytimg_gstatic_and_normalization_edges() {
    assert_eq!(
        upgrade_cover_url("https://i.ytimg.com/vi/dQw4w9WgXcQ/default.jpg", BUCKET_CARD),
        "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"
    );
    assert_eq!(
        upgrade_cover_url(
            "https://www.gstatic.com/youtube/media/ytm/images/pbg/liked-music-@576.png",
            BUCKET_CARD
        ),
        "https://www.gstatic.com/youtube/media/ytm/images/pbg/liked-music-@576.png"
    );
    assert_eq!(normalize_cover_url("   "), None);
    let (_, id_small) = CoverLoader::key_and_id(
        "https://lh3.googleusercontent.com/same=w60-h60-l90-rj",
        BUCKET_CARD,
    );
    let (_, id_large) = CoverLoader::key_and_id(
        "https://lh3.googleusercontent.com/same=w544-h544-l90-rj",
        BUCKET_CARD,
    );
    assert_eq!(id_small, id_large);
}

#[test]
fn resolve_or_request_stays_hot_after_gpu_upload_releases_cpu_bytes() {
    let (tx, _rx) = mpsc::channel();
    let mut loader = CoverLoader::new(None, None, std::env::temp_dir(), tx, WakeupHandle::noop());
    let mut cache = ImageCache::new(1024 * 1024, 8);
    let url = "https://lh3.googleusercontent.com/cover=w120-h120-l90-rj";
    let rgba = vec![180u8; 32 * 32 * 4];
    let img = ImageData::from_rgba8_as_bgra_premul(32, 32, &rgba).unwrap();

    let (_, card_id) = CoverLoader::key_and_id(url, BUCKET_CARD);
    cache.insert(card_id, img);
    // Simulate GPU backend uploading and immediately freeing host CPU pixels!
    let (_evict, uploads) = cache.drain_sync_release_cpu();
    assert_eq!(uploads.len(), 1);
    assert_eq!(cache.cpu_bytes(), 0);
    // CoverLoader MUST still hit GPU residency without re-downloading!
    assert_eq!(
        loader.resolve_or_request(&mut cache, Some(url), BUCKET_CARD),
        Some(card_id)
    );
    // After DEVICE_REMOVED recovery, residency clears so CoverLoader transparently reloads from disk.
    cache.recover_after_device_loss();
    assert_eq!(loader.resolve_or_request(&mut cache, Some(url), BUCKET_CARD), None);
}

#[test]
fn decode_square_bgra_and_blurred_aura_trim_letterbox_and_produce_premul_bgra() {
    let mut img = RgbaImage::from_pixel(160, 120, Rgba([0, 0, 0, 255]));
    for y in 16..104 {
        for x in 0..160 {
            img.put_pixel(x, y, Rgba([230, 170, 90, 255]));
        }
    }
    let mut png = Vec::new();
    img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("encode PNG");

    let decoded = decode_square_bgra(&png, 64).expect("decode letterboxed ytimg");
    assert_eq!(decoded.width, 64);
    assert_eq!(decoded.height, 64);
    assert_eq!(decoded.format, PixelFormat::Bgra8Premul);
    assert!(decoded.pixels[32 * 4 + 2] > 180, "top letterbox trimmed");

    let aura = decode_blurred_aura_bgra(&png).expect("decode blurred aura");
    assert_eq!(aura.width, AURA_EDGE);
    assert_eq!(aura.height, AURA_EDGE);
    assert_eq!(aura.format, PixelFormat::Bgra8Premul);
}
