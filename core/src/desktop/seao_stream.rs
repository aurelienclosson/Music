//! In-RAM `.seao` v2 authenticated stream reader and `libmpv` custom `mpv_stream_cb_add_ro`
//! protocol handler (`seao://<track_id>`).
//!
//! Enforces strict zero-leak offline playback invariants:
//! - Decrypts 64 KiB `ChaCha20-Poly1305` AEAD chunks on demand strictly in RAM with zero
//!   plaintext disk files and zero localhost TCP sockets.
//! - Rejects path traversal or malformed track IDs via `crate::offline::seao::is_safe_id`.
//! - Volatile-zeroizes derived AEAD file keys and cached plaintext chunk buffers on buffer swap
//!   and stream close (`Drop`).
//! - Wraps all 6 C ABI callbacks with `std::panic::catch_unwind` so Rust panics never unwind
//!   across FFI.

use std::cell::UnsafeCell;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::ptr;
use std::sync::atomic::{compiler_fence, AtomicBool, Ordering};
use std::sync::Arc;

use crate::offline::seao::{
    self, chunk_disk_offset, chunk_plain_len, decrypt_chunk, derive_file_keys, is_safe_id,
    read_container_header, SeaoFileKeys, SeaoHeader, SEAO_TAG_LEN,
};
use crate::runtime::SeaowRuntime;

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

/// Overwrites `bytes` with zeros using volatile stores and a sequential memory barrier so
/// release-mode dead-store elimination cannot elide secret wiping.
pub(crate) fn volatile_zeroize(bytes: &mut [u8]) {
    for byte in bytes.iter_mut() {
        // SAFETY: `byte` is a valid, aligned, uniquely borrowed mutable reference.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    compiler_fence(Ordering::SeqCst);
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
    cancelled: bool,
}

/// FFI stream cookie isolating the cross-thread atomic `cancelled` flag from mutable reader state.
struct SeaoStreamCookie {
    cancelled: AtomicBool,
    reader: UnsafeCell<SeaoStreamReader>,
}

impl Drop for SeaoStreamReader {
    fn drop(&mut self) {
        volatile_zeroize(&mut self.cached_chunk_plain);
        volatile_zeroize(&mut self.ct_scratch);
        volatile_zeroize(&mut self.keys.file_key);
        volatile_zeroize(&mut self.keys.header_key);
        volatile_zeroize(&mut self.keys.nonce_prefix);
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
            cancelled: false,
        })
    }

    /// Total plaintext byte length of the decrypted audio stream.
    pub const fn payload_len(&self) -> u64 {
        self.header.payload_len
    }

    /// Marks the stream cancelled so subsequent reads/seeks abort immediately without blocking.
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    /// Seeks the logical plaintext read cursor to `offset` (`0..=payload_len`).
    pub fn seek_to(&mut self, offset: u64) -> Result<u64, String> {
        self.seek_to_with_cancel(offset, None)
    }

    fn seek_to_with_cancel(
        &mut self,
        offset: u64,
        cancel_flag: Option<&AtomicBool>,
    ) -> Result<u64, String> {
        if self.cancelled || cancel_flag.is_some_and(|f| f.load(Ordering::SeqCst)) {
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
        self.read_into_with_cancel(out, None)
    }

    fn read_into_with_cancel(
        &mut self,
        out: &mut [u8],
        cancel_flag: Option<&AtomicBool>,
    ) -> Result<usize, String> {
        if self.cancelled || cancel_flag.is_some_and(|f| f.load(Ordering::SeqCst)) {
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
            if self.cancelled || cancel_flag.is_some_and(|f| f.load(Ordering::SeqCst)) {
                return Err("stream_cancelled".into());
            }
            let plain = decrypt_chunk(&self.keys, &self.header, chunk_idx, &self.ct_scratch)
                .map_err(str::to_owned)?;
            volatile_zeroize(&mut self.cached_chunk_plain);
            self.cached_chunk_plain = plain;
            self.cached_chunk_index = Some(chunk_idx);
        }

        if offset_in_chunk >= self.cached_chunk_plain.len() {
            return Ok(0);
        }
        let avail = self.cached_chunk_plain.len() - offset_in_chunk;
        let to_copy = avail.min(out.len());
        out[..to_copy]
            .copy_from_slice(&self.cached_chunk_plain[offset_in_chunk..offset_in_chunk + to_copy]);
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
///
/// # Safety
/// Must only be called by `libmpv` with a valid `SeaoProtocolContext` `user_data`, a
/// NUL-terminated `uri`, and a writable `MpvStreamCbInfo` pointer.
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
        let Some(mut src) = ctx.runtime.offline.get_encrypted_source(track_id) else {
            return MPV_ERROR_LOADING_FAILED;
        };
        let open_res = SeaoStreamReader::open_from_file(&src.path, &src.key);
        volatile_zeroize(&mut src.key);
        let Ok(reader) = open_res else {
            return MPV_ERROR_LOADING_FAILED;
        };
        let boxed = Box::new(SeaoStreamCookie {
            cancelled: AtomicBool::new(false),
            reader: UnsafeCell::new(reader),
        });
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
        if cookie.is_null() {
            return -1;
        }
        let cookie_ptr = cookie.cast::<SeaoStreamCookie>();
        // SAFETY: Raw pointer field projection touches only the disjoint `cancelled` field.
        let cancelled = unsafe { &*ptr::addr_of!((*cookie_ptr).cancelled) };
        if cancelled.load(Ordering::SeqCst) {
            return -1;
        }
        if nbytes == 0 {
            return 0;
        }
        if buf.is_null() {
            return -1;
        }
        let cap = usize::try_from(nbytes).unwrap_or(65_536).min(1024 * 1024);
        if cap == 0 {
            return 0;
        }
        // SAFETY: `buf` is non-null and writable for at least `cap > 0` bytes per `mpv/stream_cb.h`.
        let slice = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), cap) };
        // SAFETY: `libmpv` serializes `read`/`seek`/`size`/`close`, and `cancel_fn` touches only
        // the disjoint `cancelled` field, so `&mut SeaoStreamReader` never aliases across threads.
        let reader = unsafe { &mut *(*ptr::addr_of!((*cookie_ptr).reader)).get() };
        match reader.read_into_with_cancel(slice, Some(cancelled)) {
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
        let cookie_ptr = cookie.cast::<SeaoStreamCookie>();
        // SAFETY: Disjoint field projections on live `SeaoStreamCookie` allocation.
        let cancelled = unsafe { &*ptr::addr_of!((*cookie_ptr).cancelled) };
        if cancelled.load(Ordering::SeqCst) {
            return MPV_ERROR_GENERIC;
        }
        let reader = unsafe { &mut *(*ptr::addr_of!((*cookie_ptr).reader)).get() };
        match reader.seek_to_with_cancel(offset as u64, Some(cancelled)) {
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
        let cookie_ptr = cookie.cast::<SeaoStreamCookie>();
        // SAFETY: Disjoint `reader` field projection; serialized with `read`/`seek`/`close`.
        let reader = unsafe { &*(*ptr::addr_of!((*cookie_ptr).reader)).get() };
        i64::try_from(reader.payload_len()).unwrap_or(MPV_ERROR_GENERIC)
    }));
    res.unwrap_or(MPV_ERROR_GENERIC)
}

unsafe extern "C" fn seao_cancel(cookie: *mut c_void) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if !cookie.is_null() {
            let cookie_ptr = cookie.cast::<SeaoStreamCookie>();
            // SAFETY: `cancel_fn` may run concurrently on another thread; projecting strictly to
            // the disjoint `AtomicBool` field never creates a reference to `reader` or the whole
            // cookie struct.
            unsafe {
                (*ptr::addr_of!((*cookie_ptr).cancelled)).store(true, Ordering::SeqCst);
            }
        }
    }));
}

unsafe extern "C" fn seao_close(cookie: *mut c_void) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if !cookie.is_null() {
            // SAFETY: Reclaims the exact `Box<SeaoStreamCookie>` allocated in `seao_open_ro`
            // strictly after `libmpv` has finished all stream callbacks.
            drop(unsafe { Box::from_raw(cookie.cast::<SeaoStreamCookie>()) });
        }
    }));
}

/// Returns the custom `libmpv` protocol scheme (`"seao"`).
pub const fn seao_protocol_scheme() -> &'static str {
    let _ = seao::SEAO_MAGIC;
    "seao"
}
