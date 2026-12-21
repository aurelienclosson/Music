//! UniFFI wrappers for `.seao` v2 authenticated offline containers, 64 KiB AEAD chunked byte-range
//! decryption, HTTP `Range` parsing, and SSRF-safe media URL allowlists.
//!
//! Delegates 100% of cryptographic and range validation logic to [`crate::offline::seao`] so
//! Desktop and Android offline stores share identical on-disk format and RAM-only decryption.

use std::{fs::File, path::Path};

use hkdf::Hkdf;
use serde::Serialize;
use sha2::Sha256;

use crate::offline::seao;

use super::FfiError;

const ACCOUNT_MASTER_KEY_INFO: &[u8] = b"seaow-music-account-master-key-v2";

/// Media URL category enforced by [`ffi_is_allowed_media_url`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiMediaUrlKind {
    Stream,
    Cover,
    AnyMedia,
}

/// HKDF-SHA256 per-container derived subkeys from [`crate::offline::seao::derive_file_keys`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiSeaoDerivedKeys {
    pub file_key: Vec<u8>,
    pub header_key: Vec<u8>,
    pub nonce_prefix: Vec<u8>,
}

/// Verified `.seao` v2 container metadata returned after encryption or header inspection.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiSeaoContainerInfo {
    pub payload_len: u64,
    pub chunk_size: u32,
    pub mime_type: String,
    pub container_len: u64,
}

/// Decrypted RAM-only byte slice from a `.seao` v2 container along with total payload metadata.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiSeaoRangeSlice {
    pub bytes: Vec<u8>,
    pub start: u64,
    pub end: u64,
    pub payload_len: u64,
    pub mime_type: String,
}

/// Validated inclusive HTTP byte range (`200 OK` full payload or `206 Partial Content` slice).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiHttpByteRange {
    pub start: u64,
    pub end: u64,
    pub length: u64,
    pub total_len: u64,
    pub is_partial: bool,
}

/// Normalized 544x544 cover artwork URL and deduplicated 24-character SHA-256 hex hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiNormalizedCover {
    pub fetch_url: String,
    pub hash: String,
}

fn parse_32_byte_key(bytes: &[u8], name: &str) -> Result<[u8; 32], FfiError> {
    bytes.try_into().map_err(|_| FfiError::InvalidArgument {
        reason: format!("{name} must be exactly 32 bytes (got {})", bytes.len()),
    })
}

fn require_non_empty_path(path: &str) -> Result<&Path, FfiError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(FfiError::InvalidArgument {
            reason: "container path must not be empty".into(),
        });
    }
    Ok(Path::new(trimmed))
}

fn map_seao_error(err: String) -> FfiError {
    match err.as_str() {
        "range_not_satisfiable" => FfiError::RangeNotSatisfiable { reason: err },
        "account_mismatch"
        | "chunk_authentication_failed"
        | "invalid_magic"
        | "invalid_header_reserved"
        | "invalid_chunk_size"
        | "invalid_chunk_index"
        | "invalid_payload_length"
        | "encrypt_chunk_failed"
        | "chunk_index_overflow" => FfiError::Crypto { reason: err },
        _ if err.starts_with("csprng_failed") => FfiError::Crypto { reason: err },
        _ => FfiError::Io { reason: err },
    }
}

/// Derives per-file `.seao` v2 AEAD keys (`file_key`, `header_key`, `nonce_prefix`) via HKDF-SHA256.
#[uniffi::export]
pub fn ffi_derive_seao_key(
    account_key: Vec<u8>,
    salt: Vec<u8>,
) -> Result<FfiSeaoDerivedKeys, FfiError> {
    let ak = parse_32_byte_key(&account_key, "account_key")?;
    let s = parse_32_byte_key(&salt, "salt")?;
    let derived = seao::derive_file_keys(&ak, &s);
    Ok(FfiSeaoDerivedKeys {
        file_key: derived.file_key.to_vec(),
        header_key: derived.header_key.to_vec(),
        nonce_prefix: derived.nonce_prefix.to_vec(),
    })
}

/// Derives a deterministic 32-byte account-bound master key from a non-empty `account_id` and
/// a hardware-backed `device_secret` (`>= 16` bytes) via HKDF-SHA256.
#[uniffi::export]
pub fn ffi_derive_account_master_key(
    account_id: String,
    device_secret: Vec<u8>,
) -> Result<Vec<u8>, FfiError> {
    let trimmed_account = account_id.trim();
    if trimmed_account.is_empty() {
        return Err(FfiError::InvalidArgument {
            reason: "account_id must not be empty".into(),
        });
    }
    if device_secret.len() < 16 {
        return Err(FfiError::InvalidArgument {
            reason: "device_secret must be at least 16 bytes".into(),
        });
    }
    let hk = Hkdf::<Sha256>::new(Some(trimmed_account.as_bytes()), &device_secret);
    let mut out = [0u8; 32];
    hk.expand(ACCOUNT_MASTER_KEY_INFO, &mut out)
        .map_err(|_| FfiError::Crypto {
            reason: "hkdf_expand_failed".into(),
        })?;
    Ok(out.to_vec())
}

/// Atomically encrypts `plaintext` into an authenticated `.seao` v2 container on disk with owner-only
/// permissions (`0600` / `0700`) and 64 KiB ChaCha20-Poly1305 chunks.
#[uniffi::export]
pub fn ffi_encrypt_seao_v2(
    path: String,
    account_key: Vec<u8>,
    plaintext: Vec<u8>,
    mime_type: String,
) -> Result<FfiSeaoContainerInfo, FfiError> {
    let target = require_non_empty_path(&path)?;
    let ak = parse_32_byte_key(&account_key, "account_key")?;
    let payload_len = plaintext.len() as u64;
    let container_len = seao::write_encrypted_blob(target, &ak, &plaintext, &mime_type)
        .map_err(map_seao_error)?;
    let canonical_mime = seao::code_to_mime(seao::mime_to_code(&mime_type)).to_owned();
    Ok(FfiSeaoContainerInfo {
        payload_len,
        chunk_size: seao::SEAO_CHUNK_SIZE,
        mime_type: canonical_mime,
        container_len,
    })
}

/// Authenticates the 80-byte `.seao` v2 header and verifies exact on-disk file size without reading
/// audio chunks (ideal for Media3 `DataSource.open()`).
#[uniffi::export]
pub fn ffi_inspect_seao_v2(
    path: String,
    account_key: Vec<u8>,
) -> Result<FfiSeaoContainerInfo, FfiError> {
    let target = require_non_empty_path(&path)?;
    let ak = parse_32_byte_key(&account_key, "account_key")?;
    let mut file = File::open(target).map_err(|e| FfiError::Io {
        reason: e.to_string(),
    })?;
    let header = seao::read_container_header(&mut file, &ak).map_err(map_seao_error)?;
    let container_len = seao::expected_container_len(header.payload_len, header.chunk_size)
        .ok_or_else(|| FfiError::Crypto {
            reason: "invalid_payload_length".into(),
        })?;
    Ok(FfiSeaoContainerInfo {
        payload_len: header.payload_len,
        chunk_size: header.chunk_size,
        mime_type: header.mime_type,
        container_len,
    })
}

/// Authenticates and decrypts an inclusive `[start..=end]` byte range from a `.seao` v2 container
/// strictly in RAM across 64 KiB AEAD chunk boundaries.
#[uniffi::export]
pub fn ffi_decrypt_seao_v2_range(
    path: String,
    account_key: Vec<u8>,
    start: u64,
    end: u64,
) -> Result<FfiSeaoRangeSlice, FfiError> {
    let target = require_non_empty_path(&path)?;
    let ak = parse_32_byte_key(&account_key, "account_key")?;
    let (bytes, header) =
        seao::read_encrypted_range(target, &ak, start, end).map_err(map_seao_error)?;
    let clamped_end = end.min(header.payload_len.saturating_sub(1));
    Ok(FfiSeaoRangeSlice {
        bytes,
        start,
        end: clamped_end,
        payload_len: header.payload_len,
        mime_type: header.mime_type,
    })
}

/// Parses an HTTP `Range: bytes=start-end` header against `total_len` using
/// [`crate::offline::seao::parse_byte_range`].
#[uniffi::export]
pub fn ffi_parse_http_byte_range(
    range_header: Option<String>,
    total_len: u64,
) -> Result<FfiHttpByteRange, FfiError> {
    match seao::parse_byte_range(range_header.as_deref(), total_len) {
        Ok(Some((start, end))) => Ok(FfiHttpByteRange {
            start,
            end,
            length: end - start + 1,
            total_len,
            is_partial: true,
        }),
        Ok(None) => {
            let end = total_len.saturating_sub(1);
            Ok(FfiHttpByteRange {
                start: 0,
                end,
                length: total_len,
                total_len,
                is_partial: false,
            })
        }
        Err(()) => Err(FfiError::RangeNotSatisfiable {
            reason: "invalid_or_unsatisfiable_byte_range".into(),
        }),
    }
}

/// Enforces SSRF-safe HTTPS host allowlists for media streams (`googlevideo.com`, `youtube.com`)
/// and cover artwork (`googleusercontent.com`, `ggpht.com`, `ytimg.com`, `music.youtube.com`).
#[uniffi::export]
pub fn ffi_is_allowed_media_url(url: String, kind: FfiMediaUrlKind) -> bool {
    match kind {
        FfiMediaUrlKind::Stream => seao::is_allowed_stream_url(&url),
        FfiMediaUrlKind::Cover => seao::is_allowed_cover_url(&url),
        FfiMediaUrlKind::AnyMedia => {
            seao::is_allowed_stream_url(&url) || seao::is_allowed_cover_url(&url)
        }
    }
}

/// Normalizes a Google cover thumbnail URL to `544x544` and computes its canonical 24-hex SHA-256 ID.
#[uniffi::export]
pub fn ffi_normalize_cover_url(url: String) -> FfiNormalizedCover {
    let (fetch_url, hash) = seao::normalize_cover_url(&url);
    FfiNormalizedCover { fetch_url, hash }
}
