//! In-RAM `.seao` v2 authenticated stream reader and `libmpv` custom `mpv_stream_cb_add_ro`
//! protocol handler (`seao://<track_id>`).
//!
//! Enforces strict zero-leak offline playback invariants:
//! - Decrypts 64 KiB `ChaCha20-Poly1305` AEAD chunks on demand strictly in RAM with zero
//!   plaintext disk files and zero localhost TCP sockets.
//! - Rejects path traversal or malformed track IDs via `seaowcore::offline::seao::is_safe_id`.
//! - Zeroizes derived AEAD file keys and cached plaintext chunk buffers on stream close (`Drop`).
//! - Wraps all C ABI callbacks with `std::panic::catch_unwind` so Rust panics never unwind across FFI.

use std::ffi::{c_char, c_int, c_void, CStr};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use seaowcore::offline::seao::{
    self, chunk_disk_offset, chunk_plain_len, decrypt_chunk, derive_file_keys, is_safe_id,
    read_container_header, SeaoFileKeys, SeaoHeader, SEAO_TAG_LEN,
};
use seaowcore::runtime::SeaowRuntime;

/// `MPV_ERROR_SUCCESS` (`0`).
pub const MPV_ERROR_SUCCESS: c_int = 0;
/// `MPV_ERROR_LOADING_FAILED` (`-13`).
pub const MPV_ERROR_LOADING_FAILED: c_int = -13;
/// `MPV_ERROR_GENERIC` (`-20`).
pub const MPV_ERROR_GENERIC: i64 = -20;

/// C ABI read callback (`mpv/stream_cb.h`).
pub type MpvStreamCbReadFn = unsafe extern "C" fn(*mut c_void, *mut c_char, u64) -> i64;
/// C ABI seek callback (`mpv/stream_cb.h`).
pub type MpvStreamCbSeekFn = unsafe extern "C" fn(*mut c_void, i64) -> i64;
/// C ABI size callback (`mpv/stream_cb.h`).
pub type MpvStreamCbSizeFn = unsafe extern "C" fn(*mut c_void) -> i64;
/// C ABI close callback (`mpv/stream_cb.h`).
pub type MpvStreamCbCloseFn = unsafe extern "C" fn(*mut c_void);
/// C ABI cancel callback (`mpv/stream_cb.h`, API >= 1.106).
pub type MpvStreamCbCancelFn = unsafe extern "C" fn(*mut c_void);
/// C ABI protocol open callback (`mpv/stream_cb.h`).
pub type MpvStreamCbOpenRoFn =
    unsafe extern "C" fn(*mut c_void, *mut c_char, *mut MpvStreamCbInfo) -> c_int;

/// `struct mpv_stream_cb_info` matching `mpv/stream_cb.h` layout exactly.
#[repr(C)]
pub struct MpvStreamCbInfo {
    pub cookie: *mut c_void,
    pub read_fn: Option<MpvStreamCbReadFn>,
    pub seek_fn: Option<MpvStreamCbSeekFn>,
    pub size_fn: Option<MpvStreamCbSizeFn>,
    pub close_fn: Option<MpvStreamCbCloseFn>,
    pub cancel_fn: Option<MpvStreamCbCancelFn>,
}

/// Protocol-level context owned by `MpvClient` until after `mpv_terminate_destroy` completes.
pub struct SeaoProtocolContext {
    pub runtime: Arc<SeaowRuntime>,
}

/// Stateful in-RAM `.seao` v2 chunked AEAD stream reader backing a single `seao://<track_id>` URI.
pub struct SeaoStreamReader {
    file: File,
    header: SeaoHeader,
    keys: SeaoFileKeys,
    cursor: u64,
    cached_chunk_index: Option<u64>,
    cached_chunk_plain: Vec<u8>,
    ct_scratch: Vec<u8>,
    cancelled: AtomicBool,
}

impl Drop for SeaoStreamReader {
    fn drop(&mut self) {
        self.cached_chunk_plain.fill(0);
        self.ct_scratch.fill(0);
        self.keys.file_key.fill(0);
        self.keys.header_key.fill(0);
        self.keys.nonce_prefix.fill(0);
    }
}

impl SeaoStreamReader {
    /// Opens and cryptographically authenticates the 80-byte `.seao` v2 header in RAM.
    pub fn open_from_file(path: &Path, account_key: &[u8; 32]) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let header = read_container_header(&mut file, account_key)?;
        let keys = derive_file_keys(account_key, &header.salt);
        Ok(Self {
            file,
            header,
            keys,
            cursor: 0,
            cached_chunk_index: None,
            cached_chunk_plain: Vec::new(),
            ct_scratch: Vec::new(),
            cancelled: AtomicBool::new(false),
        })
    }

    /// Total plaintext byte length of the decrypted audio stream.
    pub const fn payload_len(&self) -> u64 {
        self.header.payload_len
    }

    /// Marks the stream cancelled so subsequent reads/seeks abort immediately without blocking.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// Seeks the logical plaintext read cursor to `offset` (`0..=payload_len`).
    pub fn seek_to(&mut self, offset: u64) -> Result<u64, String> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err("stream_cancelled".into());
        }
        if offset > self.header.payload_len {
            return Err("seek_out_of_bounds".into());
        }
        self.cursor = offset;
        Ok(self.cursor)
    }

    /// Reads up to `out.len()` decrypted bytes at the current logical cursor strictly in RAM.
    pub fn read_into(&mut self, out: &mut [u8]) -> Result<usize, String> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err("stream_cancelled".into());
        }
        if out.is_empty() || self.cursor >= self.header.payload_len {
            return Ok(0);
        }

        let cs = u64::from(self.header.chunk_size);
        let chunk_idx = self.cursor / cs;
        let offset_in_chunk = (self.cursor % cs) as usize;

        if self.cached_chunk_index != Some(chunk_idx) {
            let plain_len =
                chunk_plain_len(self.header.payload_len, self.header.chunk_size, chunk_idx)
                    .ok_or_else(|| "invalid_chunk_index".to_owned())?;
            let disk_offset = chunk_disk_offset(self.header.chunk_size, chunk_idx)
                .ok_or_else(|| "invalid_chunk_offset".to_owned())?;
            self.file
                .seek(SeekFrom::Start(disk_offset))
                .map_err(|e| e.to_string())?;
            let ct_len = plain_len + SEAO_TAG_LEN as usize;
            self.ct_scratch.resize(ct_len, 0);
            self.file
                .read_exact(&mut self.ct_scratch)
                .map_err(|e| e.to_string())?;
            let plain = decrypt_chunk(&self.keys, &self.header, chunk_idx, &self.ct_scratch)
                .map_err(str::to_owned)?;
            self.cached_chunk_plain.fill(0);
            self.cached_chunk_plain = plain;
            self.cached_chunk_index = Some(chunk_idx);
        }

        if offset_in_chunk >= self.cached_chunk_plain.len() {
            return Ok(0);
        }
        let avail = self.cached_chunk_plain.len() - offset_in_chunk;
        let to_copy = avail.min(out.len());
        out[..to_copy].copy_from_slice(&self.cached_chunk_plain[offset_in_chunk..offset_in_chunk + to_copy]);
        self.cursor += to_copy as u64;
        Ok(to_copy)
    }
}

/// Extracts and validates the `<track_id>` from a `seao://<track_id>` URI.
pub fn parse_seao_uri(uri: &str) -> Option<&str> {
    let raw = uri.trim().strip_prefix("seao://")?;
    let id = raw.split(['?', '#']).next().unwrap_or(raw).trim();
    is_safe_id(id).then_some(id)
}

/// Formats the canonical custom-protocol URI for in-RAM `.seao` v2 playback inside `libmpv`.
pub fn format_seao_uri(track_id: &str) -> Option<String> {
    let clean = track_id.trim();
    is_safe_id(clean).then(|| format!("seao://{clean}"))
}

/// `mpv_stream_cb_open_ro_fn` entrypoint registered under protocol `"seao"`.
pub unsafe extern "C" fn seao_open_ro(
    user_data: *mut c_void,
    uri: *mut c_char,
    info: *mut MpvStreamCbInfo,
) -> c_int {
    let res = panic::catch_unwind(AssertUnwindSafe(|| {
        if user_data.is_null() || uri.is_null() || info.is_null() {
            return MPV_ERROR_LOADING_FAILED;
        }
        // SAFETY: `user_data` points to `SeaoProtocolContext` owned by `MpvClient`.
        let ctx = unsafe { &*(user_data as *const SeaoProtocolContext) };
        // SAFETY: `uri` is a valid NUL-terminated C string passed by `libmpv`.
        let Ok(uri_str) = unsafe { CStr::from_ptr(uri) }.to_str() else {
            return MPV_ERROR_LOADING_FAILED;
        };
        let Some(track_id) = parse_seao_uri(uri_str) else {
            return MPV_ERROR_LOADING_FAILED;
        };
        let Some(src) = ctx.runtime.offline.get_encrypted_source(track_id) else {
            return MPV_ERROR_LOADING_FAILED;
        };
        let Ok(reader) = SeaoStreamReader::open_from_file(&src.path, &src.key) else {
            return MPV_ERROR_LOADING_FAILED;
        };
        let boxed = Box::new(reader);
        // SAFETY: `info` is a valid writable pointer supplied by `libmpv`.
        let out = unsafe { &mut *info };
        out.cookie = Box::into_raw(boxed).cast::<c_void>();
        out.read_fn = Some(seao_read);
        out.seek_fn = Some(seao_seek);
        out.size_fn = Some(seao_size);
        out.close_fn = Some(seao_close);
        out.cancel_fn = Some(seao_cancel);
        MPV_ERROR_SUCCESS
    }));
    res.unwrap_or(MPV_ERROR_LOADING_FAILED)
}

unsafe extern "C" fn seao_read(cookie: *mut c_void, buf: *mut c_char, nbytes: u64) -> i64 {
    let res = panic::catch_unwind(AssertUnwindSafe(|| {
        if cookie.is_null() || (buf.is_null() && nbytes > 0) {
            return -1;
        }
        // SAFETY: `cookie` is the `Box<SeaoStreamReader>` installed in `seao_open_ro`.
        let reader = unsafe { &mut *(cookie as *mut SeaoStreamReader) };
        let cap = usize::try_from(nbytes).unwrap_or(65_536).min(1024 * 1024);
        // SAFETY: `buf` is writable for at least `nbytes >= cap` bytes per `mpv/stream_cb.h`.
        let slice = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), cap) };
        match reader.read_into(slice) {
            Ok(n) => i64::try_from(n).unwrap_or(-1),
            Err(_) => -1,
        }
    }));
    res.unwrap_or(-1)
}

unsafe extern "C" fn seao_seek(cookie: *mut c_void, offset: i64) -> i64 {
    let res = panic::catch_unwind(AssertUnwindSafe(|| {
        if cookie.is_null() || offset < 0 {
            return MPV_ERROR_GENERIC;
        }
        // SAFETY: `cookie` is the live `SeaoStreamReader` owned by this stream instance.
        let reader = unsafe { &mut *(cookie as *mut SeaoStreamReader) };
        match reader.seek_to(offset as u64) {
            Ok(pos) => i64::try_from(pos).unwrap_or(MPV_ERROR_GENERIC),
            Err(_) => MPV_ERROR_GENERIC,
        }
    }));
    res.unwrap_or(MPV_ERROR_GENERIC)
}

unsafe extern "C" fn seao_size(cookie: *mut c_void) -> i64 {
    let res = panic::catch_unwind(AssertUnwindSafe(|| {
        if cookie.is_null() {
            return MPV_ERROR_GENERIC;
        }
        // SAFETY: `cookie` is the live `SeaoStreamReader`.
        let reader = unsafe { &*(cookie as *const SeaoStreamReader) };
        i64::try_from(reader.payload_len()).unwrap_or(MPV_ERROR_GENERIC)
    }));
    res.unwrap_or(MPV_ERROR_GENERIC)
}

unsafe extern "C" fn seao_cancel(cookie: *mut c_void) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if !cookie.is_null() {
            // SAFETY: `cancel_fn` may run on a separate thread; `cancelled` is `AtomicBool`.
            let reader = unsafe { &*(cookie as *const SeaoStreamReader) };
            reader.cancel();
        }
    }));
}

unsafe extern "C" fn seao_close(cookie: *mut c_void) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if !cookie.is_null() {
            // SAFETY: Reclaims the exact `Box<SeaoStreamReader>` allocated in `seao_open_ro`.
            let _ = unsafe { Box::from_raw(cookie as *mut SeaoStreamReader) };
        }
    }));
}

/// Sanity helper ensuring `seao::SEAO_MAGIC` is linked for tests and diagnostics.
pub const fn seao_protocol_scheme() -> &'static str {
    let _ = seao::SEAO_MAGIC;
    "seao"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn seao_uri_parser_accepts_safe_ids_and_rejects_traversal() {
        assert_eq!(parse_seao_uri("seao://dQw4w9WgXcQ"), Some("dQw4w9WgXcQ"));
        assert_eq!(format_seao_uri("track_01-ab"), Some("seao://track_01-ab".into()));
        assert_eq!(parse_seao_uri("seao://../etc/passwd"), None);
        assert_eq!(parse_seao_uri("https://example.com/foo"), None);
        assert_eq!(format_seao_uri("../escape"), None);
    }

    #[test]
    fn seao_stream_reader_decrypts_multi_chunk_payload_seeks_and_rejects_tampering() {
        let dir = std::env::temp_dir().join(format!("seaow_seao_stream_cb_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample_track.seao");
        let account_key = [0x42u8; 32];

        // 150 KiB spanning 3 x 64 KiB AEAD chunks.
        let payload: Vec<u8> = (0..(150 * 1024))
            .map(|i| ((i * 29 + 7) & 0xff) as u8)
            .collect();
        seao::write_encrypted_blob(&path, &account_key, &payload, "audio/mp4").unwrap();

        let mut reader = SeaoStreamReader::open_from_file(&path, &account_key).unwrap();
        assert_eq!(reader.payload_len(), payload.len() as u64);

        // Stream full payload in odd-sized reads crossing chunk boundaries.
        let mut collected = Vec::new();
        let mut buf = [0u8; 10_007];
        loop {
            let n = reader.read_into(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            collected.extend_from_slice(&buf[..n]);
        }
        assert_eq!(collected, payload);

        // Seek backwards across chunk boundary and verify exact decrypted bytes.
        assert_eq!(reader.seek_to(65_500).unwrap(), 65_500);
        let mut cross = [0u8; 256];
        let mut got = 0;
        while got < cross.len() {
            let n = reader.read_into(&mut cross[got..]).unwrap();
            assert!(n > 0);
            got += n;
        }
        assert_eq!(&cross[..], &payload[65_500..65_500 + 256]);

        // Cancel halts subsequent reads.
        reader.cancel();
        assert!(reader.read_into(&mut cross).is_err());

        // Wrong account key fails header authentication immediately.
        let wrong_key = [0x99u8; 32];
        assert!(SeaoStreamReader::open_from_file(&path, &wrong_key).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
