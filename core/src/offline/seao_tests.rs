//! Unit tests for `.seao` v2 offline container AEAD cryptography, byte ranges, and URL allowlists.

use std::fs::{self, File};
use std::sync::Arc;

use super::*;

#[test]
fn seao_container_encrypts_authenticates_and_decrypts_arbitrary_ranges() {
    let dir = std::env::temp_dir().join(format!("seao-crypto-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let account_key = [0x42u8; 32];
    let wrong_key = [0x99u8; 32];
    // Create 150 KiB of structured test audio payload (3 AEAD chunks at 64 KiB each)
    let plain: Vec<u8> = (0..153_600).map(|i| ((i * 73 + 19) % 251) as u8).collect();
    let path = dir.join("track_test.seao");

    let total_size = write_encrypted_blob(&path, &account_key, &plain, "audio/webm").unwrap();
    assert_eq!(
        total_size,
        expected_container_len(plain.len() as u64, SEAO_CHUNK_SIZE).unwrap()
    );

    // Raw file on disk must NOT contain the plaintext payload and must start with SEAO v2 magic
    let disk_bytes = fs::read(&path).unwrap();
    assert_eq!(&disk_bytes[0..8], SEAO_MAGIC);
    assert_ne!(&disk_bytes[SEAO_HEADER_LEN as usize..], plain.as_slice());

    // Wrong account key must be rejected by the AEAD header tag
    assert!(read_encrypted_blob(&path, &wrong_key).is_err());
    assert!(read_encrypted_range(&path, &wrong_key, 0, 1024).is_err());

    // Full read with the right account key recovers exact bytes and MIME type
    let (decrypted, mime) = read_encrypted_blob(&path, &account_key).unwrap();
    assert_eq!(mime, "audio/webm");
    assert_eq!(decrypted, plain);

    // Unaligned partial byte ranges crossing 64 KiB AEAD chunk boundaries
    for (start, end) in [
        (0u64, 0u64),
        (1, 19),
        (7, 63),
        (1023, 4096),
        (65535, 131072),
        (150_000, 153_599),
    ] {
        let (slice, hdr) = read_encrypted_range(&path, &account_key, start, end).unwrap();
        assert_eq!(hdr.payload_len, plain.len() as u64);
        assert_eq!(slice.as_slice(), &plain[start as usize..=end as usize]);
    }

    // Bit-flip in ciphertext must fail Poly1305 authentication
    let mut tampered = disk_bytes.clone();
    tampered[SEAO_HEADER_LEN as usize + 500] ^= 0x01;
    let tampered_path = dir.join("tampered.seao");
    fs::write(&tampered_path, &tampered).unwrap();
    assert_eq!(
        read_encrypted_blob(&tampered_path, &account_key).unwrap_err(),
        "chunk_authentication_failed"
    );
    assert_eq!(
        read_encrypted_range(&tampered_path, &account_key, 0, 1024).unwrap_err(),
        "chunk_authentication_failed"
    );

    // Swapping chunk 0 and chunk 1 must fail chunk-index AAD authentication
    let mut swapped = disk_bytes.clone();
    let stride = SEAO_CHUNK_SIZE as usize + SEAO_TAG_LEN as usize;
    let c0_start = SEAO_HEADER_LEN as usize;
    let c1_start = c0_start + stride;
    let (head_part, rest) = swapped.split_at_mut(c1_start);
    head_part[c0_start..c0_start + stride].swap_with_slice(&mut rest[..stride]);
    let swapped_path = dir.join("swapped.seao");
    fs::write(&swapped_path, &swapped).unwrap();
    assert_eq!(
        read_encrypted_blob(&swapped_path, &account_key).unwrap_err(),
        "chunk_authentication_failed"
    );

    // Header tampering (changing MIME code) must fail header AEAD verification
    let mut bad_header = disk_bytes;
    bad_header[52] ^= 0x01;
    let bad_hdr_path = dir.join("bad_hdr.seao");
    fs::write(&bad_hdr_path, &bad_header).unwrap();
    assert_eq!(
        read_encrypted_blob(&bad_hdr_path, &account_key).unwrap_err(),
        "account_mismatch"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn invalid_container_lengths_are_rejected_before_allocation_or_seeking() {
    let dir = std::env::temp_dir().join(format!("seao-length-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("broken.seao");
    let key = [0x42u8; 32];
    let salt = [0x17u8; 32];

    for declared_len in [1, u64::MAX] {
        fs::write(
            &path,
            encode_header(&key, &salt, declared_len, SEAO_CHUNK_SIZE, "audio/webm"),
        )
        .unwrap();
        assert_eq!(
            read_encrypted_blob(&path, &key).unwrap_err(),
            "invalid_payload_length"
        );
        assert_eq!(
            read_encrypted_range(&path, &key, 0, u64::MAX).unwrap_err(),
            "invalid_payload_length"
        );
    }

    write_encrypted_blob(&path, &key, b"complete payload", "audio/webm").unwrap();
    let file = File::options().write(true).open(&path).unwrap();
    file.set_len(SEAO_HEADER_LEN + 3).unwrap();
    drop(file);
    assert_eq!(
        read_encrypted_blob(&path, &key).unwrap_err(),
        "invalid_payload_length"
    );
    assert_eq!(
        read_encrypted_range(&path, &key, 0, 1).unwrap_err(),
        "invalid_payload_length"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn concurrent_cover_writes_leave_one_complete_container_and_no_temporary_files() {
    let dir = std::env::temp_dir().join(format!("seao-parallel-cover-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cover.seao");
    let key = [0x21u8; 32];
    let barrier = Arc::new(std::sync::Barrier::new(4));
    let writers: Vec<_> = (1..=4u8)
        .map(|byte| {
            let path = path.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let plain = vec![byte; 256 * 1024];
                barrier.wait();
                write_encrypted_blob(&path, &key, &plain, "image/jpeg").unwrap();
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }
    let (plain, mime) = read_encrypted_blob(&path, &key).unwrap();
    assert_eq!(mime, "image/jpeg");
    assert_eq!(plain.len(), 256 * 1024);
    assert!((1..=4).contains(&plain[0]));
    assert!(
        plain.iter().all(|byte| *byte == plain[0]),
        "writers cannot mix headers and ciphertext"
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn media_url_allowlists_block_ssrf_and_non_https_targets() {
    assert!(is_allowed_cover_url(
        "https://lh3.googleusercontent.com/abc=w544-h544-l90-rj"
    ));
    assert!(is_allowed_cover_url("https://yt3.ggpht.com/cover.jpg"));
    assert!(is_allowed_cover_url(
        "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"
    ));
    assert!(is_allowed_cover_url(
        "https://www.gstatic.com/youtube/media/ytm/images/pbg/liked-music-@576.png"
    ));
    assert!(!is_allowed_cover_url(
        "https://gstatic.com.evil.example/img.png"
    ));
    assert!(!is_allowed_cover_url("http://lh3.googleusercontent.com/abc"));
    assert!(!is_allowed_cover_url("https://127.0.0.1/admin"));
    assert!(!is_allowed_cover_url("https://169.254.169.254/latest/meta-data"));
    assert!(!is_allowed_cover_url(
        "https://user@lh3.googleusercontent.com/abc"
    ));
    assert!(!is_allowed_cover_url(
        "https://googleusercontent.com.evil.example/img.jpg"
    ));
    assert!(!is_allowed_cover_url("file:///etc/passwd"));

    assert!(is_allowed_stream_url(
        "https://rr1---sn-test.googlevideo.com/videoplayback?id=1"
    ));
    assert!(!is_allowed_stream_url(
        "http://rr1---sn-test.googlevideo.com/videoplayback"
    ));
    assert!(!is_allowed_stream_url(
        "https://googlevideo.com.evil.example/videoplayback"
    ));
    assert!(!is_allowed_stream_url("https://127.0.0.1:8080/videoplayback"));
}

#[test]
fn http_byte_range_parser_handles_standard_and_edge_cases() {
    assert_eq!(parse_byte_range(None, 1000), Ok(None));
    assert_eq!(parse_byte_range(Some("bytes=0-"), 1000), Ok(Some((0, 999))));
    assert_eq!(
        parse_byte_range(Some("bytes=0-499"), 1000),
        Ok(Some((0, 499)))
    );
    assert_eq!(
        parse_byte_range(Some("bytes=500-99999"), 1000),
        Ok(Some((500, 999)))
    );
    assert_eq!(
        parse_byte_range(Some("bytes=-250"), 1000),
        Ok(Some((750, 999)))
    );
    assert_eq!(parse_byte_range(Some("bytes=1000-"), 1000), Err(()));
    assert_eq!(parse_byte_range(Some("bytes=600-200"), 1000), Err(()));
    assert_eq!(parse_byte_range(Some("bytes=-0"), 1000), Err(()));
    assert_eq!(parse_byte_range(Some("bytes=0-10"), 0), Err(()));
}

#[test]
fn cover_url_normalization_deduplicates_resolutions() {
    let (u1, h1) =
        normalize_cover_url("https://lh3.googleusercontent.com/abcDEF123=w120-h120-l90-rj");
    let (u2, h2) =
        normalize_cover_url("https://lh3.googleusercontent.com/abcDEF123=w544-h544-l90-rj");
    assert_eq!(h1, h2);
    assert_eq!(
        u1,
        "https://lh3.googleusercontent.com/abcDEF123=w544-h544-l90-rj"
    );
    assert_eq!(u2, u1);

    let proxy_url = format!("http://127.0.0.1:54321/cover/tok_secret_123/{h1}");
    let (_, h_proxy) = normalize_cover_url(&proxy_url);
    assert_eq!(h_proxy, h1);
}

#[test]
fn safe_id_rejects_path_traversal_and_empty_inputs() {
    assert!(is_safe_id("dQw4w9WgXcQ"));
    assert!(is_safe_id("MPREb_123-abc"));
    assert!(!is_safe_id(""));
    assert!(!is_safe_id("../secret"));
    assert!(!is_safe_id("foo/bar"));
    assert!(!is_safe_id("foo\\bar"));
}
