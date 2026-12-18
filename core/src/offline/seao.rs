//! Authenticated `.seao` v2 offline container cryptography, byte-range parsing, cover URL
//! normalization, and SSRF-safe media URL allowlists.
//!
//! - Containers carry an 80-byte authenticated header with a per-file 32-byte CSPRNG salt and a
//!   16-byte Poly1305 header tag verifying magic, salt, length, chunk size, and MIME type.
//! - Audio streams and cover blobs are encrypted in 64 KiB ChaCha20-Poly1305 AEAD chunks with
//!   structured `chunk_index` + `is_final` AAD and per-file HKDF-SHA256 keys derived from the
//!   account-bound master key.

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Key, Nonce,
};
use hkdf::Hkdf;
use reqwest::Url;
use sha2::{Digest, Sha256};

use crate::library::fs_secure;

pub const SEAO_HEADER_LEN: u64 = 80;
pub const SEAO_CHUNK_SIZE: u32 = 65_536;
pub const SEAO_TAG_LEN: u64 = 16;
const SEAO_MIN_CHUNK_SIZE: u32 = 1024;
const SEAO_MAX_CHUNK_SIZE: u32 = 1_048_576;
pub const SEAO_MAGIC: &[u8; 8] = b"SEAO\x02\x00\x00\x00";
const SEAO_HKDF_INFO: &[u8] = b"seaow-music-offline-seao-v2";

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

pub fn is_allowed_cover_url(raw: &str) -> bool {
    let Ok(url) = Url::parse(raw.trim()) else { return false };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else { return false };
    host_matches(&host, "googleusercontent.com")
        || host_matches(&host, "ggpht.com")
        || host_matches(&host, "ytimg.com")
        || host == "music.youtube.com"
}

pub fn is_allowed_stream_url(raw: &str) -> bool {
    let Ok(url) = Url::parse(raw.trim()) else { return false };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else { return false };
    host_matches(&host, "googlevideo.com") || host_matches(&host, "youtube.com")
}

pub fn is_allowed_media_redirect(url: &Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else { return false };
    host_matches(&host, "googlevideo.com")
        || host_matches(&host, "youtube.com")
        || host_matches(&host, "googleusercontent.com")
        || host_matches(&host, "ggpht.com")
        || host_matches(&host, "ytimg.com")
}

#[derive(Clone, Debug)]
pub struct OfflineSource {
    pub path: PathBuf,
    pub account_key: [u8; 32],
    pub salt: [u8; 32],
    pub payload_len: u64,
    pub chunk_size: u32,
    pub mime_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeaoHeader {
    pub salt: [u8; 32],
    pub payload_len: u64,
    pub chunk_size: u32,
    pub mime_code: u32,
    pub mime_type: String,
}

pub fn mime_to_code(mime: &str) -> u32 {
    let base = mime.split(';').next().unwrap_or(mime).trim().to_ascii_lowercase();
    match base.as_str() {
        "audio/webm" | "video/webm" => 1,
        "audio/mp4" | "audio/x-m4a" | "video/mp4" => 2,
        "audio/mpeg" | "audio/mp3" => 3,
        "audio/ogg" | "audio/opus" => 4,
        "image/jpeg" | "image/jpg" => 10,
        "image/png" => 11,
        "image/webp" => 12,
        _ => 0,
    }
}

pub fn code_to_mime(code: u32) -> &'static str {
    match code {
        1 => "audio/webm",
        2 => "audio/mp4",
        3 => "audio/mpeg",
        4 => "audio/ogg",
        10 => "image/jpeg",
        11 => "image/png",
        12 => "image/webp",
        _ => "application/octet-stream",
    }
}

pub fn is_allowed_cover_mime(mime: &str) -> bool {
    matches!(mime_to_code(mime), 10..=12)
}

#[derive(Clone)]
pub struct SeaoFileKeys {
    pub file_key: [u8; 32],
    pub header_key: [u8; 32],
    pub nonce_prefix: [u8; 4],
}

/// Derives per-container AEAD keys and nonce prefix via HKDF-SHA256.
pub fn derive_file_keys(account_key: &[u8; 32], salt: &[u8; 32]) -> SeaoFileKeys {
    let hk = Hkdf::<Sha256>::new(Some(salt), account_key);
    let mut okm = [0u8; 68];
    hk.expand(SEAO_HKDF_INFO, &mut okm)
        .expect("68-byte HKDF-SHA256 expansion is valid");
    let mut file_key = [0u8; 32];
    let mut header_key = [0u8; 32];
    let mut nonce_prefix = [0u8; 4];
    file_key.copy_from_slice(&okm[0..32]);
    header_key.copy_from_slice(&okm[32..64]);
    nonce_prefix.copy_from_slice(&okm[64..68]);
    SeaoFileKeys { file_key, header_key, nonce_prefix }
}

fn chunk_nonce(nonce_prefix: &[u8; 4], counter: u64) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[0..4].copy_from_slice(nonce_prefix);
    nonce[4..12].copy_from_slice(&counter.to_le_bytes());
    nonce
}

fn chunk_aad(salt: &[u8; 32], chunk_size: u32, mime_code: u32, chunk_index: u64, is_final: bool) -> [u8; 57] {
    let mut aad = [0u8; 57];
    aad[0..8].copy_from_slice(SEAO_MAGIC);
    aad[8..40].copy_from_slice(salt);
    aad[40..44].copy_from_slice(&chunk_size.to_le_bytes());
    aad[44..48].copy_from_slice(&mime_code.to_le_bytes());
    aad[48..56].copy_from_slice(&chunk_index.to_le_bytes());
    aad[56] = u8::from(is_final);
    aad
}

/// Computes the exact expected `.seao` container size on disk for `payload_len` plaintext bytes.
pub fn expected_container_len(payload_len: u64, chunk_size: u32) -> Option<u64> {
    if !(SEAO_MIN_CHUNK_SIZE..=SEAO_MAX_CHUNK_SIZE).contains(&chunk_size) {
        return None;
    }
    let chunks = if payload_len == 0 {
        0u64
    } else {
        payload_len.div_ceil(u64::from(chunk_size))
    };
    let tags = chunks.checked_mul(SEAO_TAG_LEN)?;
    SEAO_HEADER_LEN.checked_add(payload_len)?.checked_add(tags)
}

/// Number of chunks in a container with `payload_len` bytes and `chunk_size`.
pub fn chunk_count(payload_len: u64, chunk_size: u32) -> u64 {
    if payload_len == 0 || chunk_size == 0 {
        0
    } else {
        payload_len.div_ceil(u64::from(chunk_size))
    }
}

/// Plaintext byte length of `chunk_index` within a container of `payload_len` bytes.
pub fn chunk_plain_len(payload_len: u64, chunk_size: u32, chunk_index: u64) -> Option<usize> {
    let total_chunks = chunk_count(payload_len, chunk_size);
    if chunk_index >= total_chunks {
        return None;
    }
    let cs = u64::from(chunk_size);
    let len = if chunk_index + 1 == total_chunks {
        let rem = payload_len % cs;
        if rem == 0 { cs } else { rem }
    } else {
        cs
    };
    usize::try_from(len).ok()
}

/// Byte offset on disk where encrypted chunk `chunk_index` starts.
pub fn chunk_disk_offset(chunk_size: u32, chunk_index: u64) -> Option<u64> {
    let stride = u64::from(chunk_size).checked_add(SEAO_TAG_LEN)?;
    SEAO_HEADER_LEN.checked_add(chunk_index.checked_mul(stride)?)
}

/// Encrypts a single plaintext chunk with ChaCha20-Poly1305 and structured AAD.
pub fn encrypt_chunk(
    keys: &SeaoFileKeys,
    salt: &[u8; 32],
    chunk_size: u32,
    mime_code: u32,
    chunk_index: u64,
    is_final: bool,
    plain: &[u8],
) -> Result<Vec<u8>, String> {
    if chunk_index == u64::MAX {
        return Err("chunk_index_overflow".into());
    }
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&keys.file_key));
    let nonce_bytes = chunk_nonce(&keys.nonce_prefix, chunk_index);
    let aad = chunk_aad(salt, chunk_size, mime_code, chunk_index, is_final);
    cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), Payload { msg: plain, aad: &aad })
        .map_err(|_| "encrypt_chunk_failed".to_owned())
}

/// Decrypts and authenticates a single ciphertext+tag chunk with ChaCha20-Poly1305.
pub fn decrypt_chunk(
    keys: &SeaoFileKeys,
    header: &SeaoHeader,
    chunk_index: u64,
    ciphertext_and_tag: &[u8],
) -> Result<Vec<u8>, &'static str> {
    let total_chunks = chunk_count(header.payload_len, header.chunk_size);
    if chunk_index >= total_chunks {
        return Err("invalid_chunk_index");
    }
    let is_final = chunk_index + 1 == total_chunks;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&keys.file_key));
    let nonce_bytes = chunk_nonce(&keys.nonce_prefix, chunk_index);
    let aad = chunk_aad(&header.salt, header.chunk_size, header.mime_code, chunk_index, is_final);
    cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), Payload { msg: ciphertext_and_tag, aad: &aad })
        .map_err(|_| "chunk_authentication_failed")
}

/// Encodes and authenticates an 80-byte `.seao` v2 header.
pub fn encode_header(account_key: &[u8; 32], salt: &[u8; 32], payload_len: u64, chunk_size: u32, mime_type: &str) -> [u8; 80] {
    let mut out = [0u8; 80];
    out[0..8].copy_from_slice(SEAO_MAGIC);
    out[8..40].copy_from_slice(salt);
    out[40..48].copy_from_slice(&payload_len.to_le_bytes());
    out[48..52].copy_from_slice(&chunk_size.to_le_bytes());
    out[52..56].copy_from_slice(&mime_to_code(mime_type).to_le_bytes());
    // out[56..64] reserved zeroes

    let keys = derive_file_keys(account_key, salt);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&keys.header_key));
    let header_nonce = chunk_nonce(&keys.nonce_prefix, u64::MAX);
    let tag = cipher
        .encrypt(Nonce::from_slice(&header_nonce), Payload { msg: b"", aad: &out[0..64] })
        .expect("header AEAD encryption cannot fail");
    out[64..80].copy_from_slice(&tag);
    out
}

/// Decodes and cryptographically authenticates an 80-byte `.seao` v2 header against `account_key`.
pub fn decode_header(raw: &[u8; 80], account_key: &[u8; 32]) -> Result<SeaoHeader, &'static str> {
    if &raw[0..8] != SEAO_MAGIC {
        return Err("invalid_magic");
    }
    if raw[56..64] != [0u8; 8] {
        return Err("invalid_header_reserved");
    }
    let mut salt = [0u8; 32];
    salt.copy_from_slice(&raw[8..40]);
    let payload_len = u64::from_le_bytes(raw[40..48].try_into().unwrap());
    let chunk_size = u32::from_le_bytes(raw[48..52].try_into().unwrap());
    let mime_code = u32::from_le_bytes(raw[52..56].try_into().unwrap());
    if !(SEAO_MIN_CHUNK_SIZE..=SEAO_MAX_CHUNK_SIZE).contains(&chunk_size) {
        return Err("invalid_chunk_size");
    }
    let keys = derive_file_keys(account_key, &salt);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&keys.header_key));
    let header_nonce = chunk_nonce(&keys.nonce_prefix, u64::MAX);
    cipher
        .decrypt(Nonce::from_slice(&header_nonce), Payload { msg: &raw[64..80], aad: &raw[0..64] })
        .map_err(|_| "account_mismatch")?;

    Ok(SeaoHeader {
        salt,
        payload_len,
        chunk_size,
        mime_code,
        mime_type: code_to_mime(mime_code).to_owned(),
    })
}

/// Generates a 32-byte cryptographically random salt via OS CSPRNG.
pub fn random_salt() -> Result<[u8; 32], String> {
    let mut salt = [0u8; 32];
    getrandom::fill(&mut salt).map_err(|e| format!("csprng_failed: {e}"))?;
    Ok(salt)
}

/// Writes an in-memory payload (such as cover artwork) into an encrypted `.seao` container atomically.
pub fn write_encrypted_blob(path: &Path, account_key: &[u8; 32], plain: &[u8], mime_type: &str) -> Result<u64, String> {
    if let Some(parent) = path.parent() {
        fs_secure::ensure_private_dir(parent).map_err(|e| e.to_string())?;
    }
    let salt = random_salt()?;
    let keys = derive_file_keys(account_key, &salt);
    let mime_code = mime_to_code(mime_type);
    let header = encode_header(account_key, &salt, plain.len() as u64, SEAO_CHUNK_SIZE, mime_type);

    // Multiple tracks often share an album cover and download it concurrently. Each
    // writer needs its own temporary file or one can truncate the other's ciphertext.
    let suffix: String = salt.iter().take(12).map(|byte| format!("{byte:02x}")).collect();
    let tmp_path = path.with_extension(format!("seao.{suffix}.tmp"));
    let total_chunks = chunk_count(plain.len() as u64, SEAO_CHUNK_SIZE);
    let result = (|| -> Result<u64, String> {
        let mut f = File::options().write(true).create_new(true).open(&tmp_path).map_err(|e| e.to_string())?;
        fs_secure::set_private_file_permissions(&tmp_path).map_err(|e| e.to_string())?;
        f.write_all(&header).map_err(|e| e.to_string())?;
        let mut written_disk = SEAO_HEADER_LEN;
        for (idx, chunk) in plain.chunks(SEAO_CHUNK_SIZE as usize).enumerate() {
            let chunk_idx = idx as u64;
            let is_final = chunk_idx + 1 == total_chunks;
            let sealed = encrypt_chunk(&keys, &salt, SEAO_CHUNK_SIZE, mime_code, chunk_idx, is_final, chunk)?;
            f.write_all(&sealed).map_err(|e| e.to_string())?;
            written_disk += sealed.len() as u64;
        }
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        fs::rename(&tmp_path, path).map_err(|e| e.to_string())?;
        Ok(written_disk)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

/// Checks the authenticated header and exact file length before allocating memory or advertising ranges.
pub fn read_container_header(file: &mut File, account_key: &[u8; 32]) -> Result<SeaoHeader, String> {
    let mut raw_header = [0u8; 80];
    file.read_exact(&mut raw_header).map_err(|e| e.to_string())?;
    let header = decode_header(&raw_header, account_key).map_err(|e| e.to_string())?;
    let actual = file.metadata().map_err(|e| e.to_string())?.len();
    let expected = expected_container_len(header.payload_len, header.chunk_size)
        .ok_or_else(|| "invalid_payload_length".to_owned())?;
    if actual != expected {
        return Err("invalid_payload_length".into());
    }
    Ok(header)
}

/// Reads and AEAD-decrypts a full `.seao` container in memory (used for cover artwork and tests).
pub fn read_encrypted_blob(path: &Path, account_key: &[u8; 32]) -> Result<(Vec<u8>, String), String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let header = read_container_header(&mut f, account_key)?;
    if header.payload_len == 0 {
        return Ok((Vec::new(), header.mime_type));
    }
    let total_len = usize::try_from(header.payload_len).map_err(|_| "payload_too_large".to_owned())?;
    let mut out = Vec::new();
    out.try_reserve_exact(total_len).map_err(|_| "payload_too_large".to_owned())?;

    let keys = derive_file_keys(account_key, &header.salt);
    let total_chunks = chunk_count(header.payload_len, header.chunk_size);
    let mut ct_buf = Vec::new();
    for chunk_idx in 0..total_chunks {
        let plain_len = chunk_plain_len(header.payload_len, header.chunk_size, chunk_idx)
            .ok_or_else(|| "invalid_payload_length".to_owned())?;
        let ct_len = plain_len + SEAO_TAG_LEN as usize;
        ct_buf.resize(ct_len, 0);
        f.read_exact(&mut ct_buf).map_err(|e| e.to_string())?;
        let plain = decrypt_chunk(&keys, &header, chunk_idx, &ct_buf).map_err(str::to_owned)?;
        out.extend_from_slice(&plain);
    }
    Ok((out, header.mime_type))
}

/// Reads and AEAD-decrypts an arbitrary byte slice `[start..=end]` from a `.seao` container.
pub fn read_encrypted_range(path: &Path, account_key: &[u8; 32], start: u64, end: u64) -> Result<(Vec<u8>, SeaoHeader), String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let header = read_container_header(&mut f, account_key)?;
    if header.payload_len == 0 || start >= header.payload_len || start > end {
        return Err("range_not_satisfiable".into());
    }
    let clamped_end = end.min(header.payload_len - 1);
    let out_len = usize::try_from(clamped_end - start + 1).map_err(|_| "payload_too_large".to_owned())?;
    let mut out = Vec::new();
    out.try_reserve_exact(out_len).map_err(|_| "payload_too_large".to_owned())?;

    let cs = u64::from(header.chunk_size);
    let first_chunk = start / cs;
    let last_chunk = clamped_end / cs;
    let seek_pos = chunk_disk_offset(header.chunk_size, first_chunk)
        .ok_or_else(|| "invalid_payload_length".to_owned())?;
    f.seek(SeekFrom::Start(seek_pos)).map_err(|e| e.to_string())?;

    let keys = derive_file_keys(account_key, &header.salt);
    let mut ct_buf = Vec::new();
    for chunk_idx in first_chunk..=last_chunk {
        let plain_len = chunk_plain_len(header.payload_len, header.chunk_size, chunk_idx)
            .ok_or_else(|| "invalid_payload_length".to_owned())?;
        ct_buf.resize(plain_len + SEAO_TAG_LEN as usize, 0);
        f.read_exact(&mut ct_buf).map_err(|e| e.to_string())?;
        let plain = decrypt_chunk(&keys, &header, chunk_idx, &ct_buf).map_err(str::to_owned)?;

        let chunk_start = chunk_idx * cs;
        let slice_start = if chunk_idx == first_chunk { (start - chunk_start) as usize } else { 0 };
        let slice_end = if chunk_idx == last_chunk {
            ((clamped_end - chunk_start) as usize + 1).min(plain.len())
        } else {
            plain.len()
        };
        out.extend_from_slice(&plain[slice_start..slice_end]);
    }
    Ok((out, header))
}

/// Parses an HTTP `Range: bytes=start-end` header against `total_len`.
/// Returns:
/// - `Ok(None)` when no `Range` header is present (`200 OK`, full body)
/// - `Ok(Some((start, end)))` for a valid inclusive byte range (`206 Partial Content`)
/// - `Err(())` when the range is malformed or out of bounds (`416 Range Not Satisfiable`)
#[allow(clippy::result_unit_err)]
pub fn parse_byte_range(range_header: Option<&str>, total_len: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(raw) = range_header.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if total_len == 0 {
        return Err(());
    }
    let spec = raw.strip_prefix("bytes=").ok_or(())?.trim();
    let first_range = spec.split(',').next().ok_or(())?.trim();
    let (start_s, end_s) = first_range.split_once('-').ok_or(())?;
    let start_s = start_s.trim();
    let end_s = end_s.trim();

    if start_s.is_empty() {
        // Suffix byte range: `bytes=-500`
        let suffix = end_s.parse::<u64>().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        let start = total_len.saturating_sub(suffix);
        Ok(Some((start, total_len - 1)))
    } else {
        let start = start_s.parse::<u64>().map_err(|_| ())?;
        if start >= total_len {
            return Err(());
        }
        let end = if end_s.is_empty() {
            total_len - 1
        } else {
            end_s.parse::<u64>().map_err(|_| ())?.min(total_len - 1)
        };
        if start > end {
            return Err(());
        }
        Ok(Some((start, end)))
    }
}

pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn extract_proxy_cover_hash(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://127.0.0.1:") {
        return None;
    }
    let (_, after_cover) = trimmed.split_once("/cover/")?;
    let (_, hash_part) = after_cover.split_once('/')?;
    let hash = hash_part.split(['?', '#']).next().unwrap_or(hash_part);
    if is_safe_id(hash) {
        Some(hash)
    } else {
        None
    }
}

/// Normalizes a Google thumbnail URL so all display sizes of the same cover map to the same hash,
/// and returns a 544x544 fetch URL alongside a 24-char hex hash.
pub fn normalize_cover_url(url: &str) -> (String, String) {
    let trimmed = url.trim();
    if let Some(existing_hash) = extract_proxy_cover_hash(trimmed) {
        return (trimmed.to_owned(), existing_hash.to_owned());
    }
    let base_for_hash = if (trimmed.contains("googleusercontent.com") || trimmed.contains("ggpht.com")) && trimmed.contains('=') {
        trimmed.rsplit_once('=').map(|(b, _)| b).unwrap_or(trimmed)
    } else {
        trimmed
    };
    let digest = Sha256::digest(base_for_hash.as_bytes());
    let hash: String = digest.iter().take(12).map(|b| format!("{b:02x}")).collect();

    let fetch_url = if trimmed.starts_with("data:") || trimmed.starts_with("http://127.0.0.1:") {
        trimmed.to_owned()
    } else if (trimmed.contains("googleusercontent.com") || trimmed.contains("ggpht.com")) && trimmed.contains('=') {
        format!("{base_for_hash}=w544-h544-l90-rj")
    } else {
        trimmed.to_owned()
    };
    (fetch_url, hash)
}

#[cfg(test)]
mod tests {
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
        assert_eq!(total_size, expected_container_len(plain.len() as u64, SEAO_CHUNK_SIZE).unwrap());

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
        for (start, end) in [(0u64, 0u64), (1, 19), (7, 63), (1023, 4096), (65535, 131072), (150_000, 153_599)] {
            let (slice, hdr) = read_encrypted_range(&path, &account_key, start, end).unwrap();
            assert_eq!(hdr.payload_len, plain.len() as u64);
            assert_eq!(slice.as_slice(), &plain[start as usize..=end as usize]);
        }

        // Bit-flip in ciphertext must fail Poly1305 authentication
        let mut tampered = disk_bytes.clone();
        tampered[SEAO_HEADER_LEN as usize + 500] ^= 0x01;
        let tampered_path = dir.join("tampered.seao");
        fs::write(&tampered_path, &tampered).unwrap();
        assert_eq!(read_encrypted_blob(&tampered_path, &account_key).unwrap_err(), "chunk_authentication_failed");
        assert_eq!(read_encrypted_range(&tampered_path, &account_key, 0, 1024).unwrap_err(), "chunk_authentication_failed");

        // Swapping chunk 0 and chunk 1 must fail chunk-index AAD authentication
        let mut swapped = disk_bytes.clone();
        let stride = SEAO_CHUNK_SIZE as usize + SEAO_TAG_LEN as usize;
        let c0_start = SEAO_HEADER_LEN as usize;
        let c1_start = c0_start + stride;
        let (head_part, rest) = swapped.split_at_mut(c1_start);
        head_part[c0_start..c0_start + stride].swap_with_slice(&mut rest[..stride]);
        let swapped_path = dir.join("swapped.seao");
        fs::write(&swapped_path, &swapped).unwrap();
        assert_eq!(read_encrypted_blob(&swapped_path, &account_key).unwrap_err(), "chunk_authentication_failed");

        // Header tampering (changing MIME code) must fail header AEAD verification
        let mut bad_header = disk_bytes;
        bad_header[52] ^= 0x01;
        let bad_hdr_path = dir.join("bad_hdr.seao");
        fs::write(&bad_hdr_path, &bad_header).unwrap();
        assert_eq!(read_encrypted_blob(&bad_hdr_path, &account_key).unwrap_err(), "account_mismatch");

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
            fs::write(&path, encode_header(&key, &salt, declared_len, SEAO_CHUNK_SIZE, "audio/webm")).unwrap();
            assert_eq!(read_encrypted_blob(&path, &key).unwrap_err(), "invalid_payload_length");
            assert_eq!(read_encrypted_range(&path, &key, 0, u64::MAX).unwrap_err(), "invalid_payload_length");
        }

        write_encrypted_blob(&path, &key, b"complete payload", "audio/webm").unwrap();
        let file = File::options().write(true).open(&path).unwrap();
        file.set_len(SEAO_HEADER_LEN + 3).unwrap();
        drop(file);
        assert_eq!(read_encrypted_blob(&path, &key).unwrap_err(), "invalid_payload_length");
        assert_eq!(read_encrypted_range(&path, &key, 0, 1).unwrap_err(), "invalid_payload_length");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn concurrent_cover_writes_leave_one_complete_container_and_no_temporary_files() {
        let dir = std::env::temp_dir().join(format!("seao-parallel-cover-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cover.seao");
        let key = [0x21u8; 32];
        let barrier = Arc::new(std::sync::Barrier::new(4));
        let writers: Vec<_> = (1..=4u8).map(|byte| {
            let path = path.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let plain = vec![byte; 256 * 1024];
                barrier.wait();
                write_encrypted_blob(&path, &key, &plain, "image/jpeg").unwrap();
            })
        }).collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let (plain, mime) = read_encrypted_blob(&path, &key).unwrap();
        assert_eq!(mime, "image/jpeg");
        assert_eq!(plain.len(), 256 * 1024);
        assert!((1..=4).contains(&plain[0]));
        assert!(plain.iter().all(|byte| *byte == plain[0]), "writers cannot mix headers and ciphertext");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn media_url_allowlists_block_ssrf_and_non_https_targets() {
        assert!(is_allowed_cover_url("https://lh3.googleusercontent.com/abc=w544-h544-l90-rj"));
        assert!(is_allowed_cover_url("https://yt3.ggpht.com/cover.jpg"));
        assert!(is_allowed_cover_url("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"));
        assert!(!is_allowed_cover_url("http://lh3.googleusercontent.com/abc"));
        assert!(!is_allowed_cover_url("https://127.0.0.1/admin"));
        assert!(!is_allowed_cover_url("https://169.254.169.254/latest/meta-data"));
        assert!(!is_allowed_cover_url("https://user@lh3.googleusercontent.com/abc"));
        assert!(!is_allowed_cover_url("https://googleusercontent.com.evil.example/img.jpg"));
        assert!(!is_allowed_cover_url("file:///etc/passwd"));

        assert!(is_allowed_stream_url("https://rr1---sn-test.googlevideo.com/videoplayback?id=1"));
        assert!(!is_allowed_stream_url("http://rr1---sn-test.googlevideo.com/videoplayback"));
        assert!(!is_allowed_stream_url("https://googlevideo.com.evil.example/videoplayback"));
        assert!(!is_allowed_stream_url("https://127.0.0.1:8080/videoplayback"));
    }

    #[test]
    fn http_byte_range_parser_handles_standard_and_edge_cases() {
        assert_eq!(parse_byte_range(None, 1000), Ok(None));
        assert_eq!(parse_byte_range(Some("bytes=0-"), 1000), Ok(Some((0, 999))));
        assert_eq!(parse_byte_range(Some("bytes=0-499"), 1000), Ok(Some((0, 499))));
        assert_eq!(parse_byte_range(Some("bytes=500-99999"), 1000), Ok(Some((500, 999))));
        assert_eq!(parse_byte_range(Some("bytes=-250"), 1000), Ok(Some((750, 999))));
        assert_eq!(parse_byte_range(Some("bytes=1000-"), 1000), Err(()));
        assert_eq!(parse_byte_range(Some("bytes=600-200"), 1000), Err(()));
        assert_eq!(parse_byte_range(Some("bytes=-0"), 1000), Err(()));
        assert_eq!(parse_byte_range(Some("bytes=0-10"), 0), Err(()));
    }

    #[test]
    fn cover_url_normalization_deduplicates_resolutions() {
        let (u1, h1) = normalize_cover_url("https://lh3.googleusercontent.com/abcDEF123=w120-h120-l90-rj");
        let (u2, h2) = normalize_cover_url("https://lh3.googleusercontent.com/abcDEF123=w544-h544-l90-rj");
        assert_eq!(h1, h2);
        assert_eq!(u1, "https://lh3.googleusercontent.com/abcDEF123=w544-h544-l90-rj");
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
}
