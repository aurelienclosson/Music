//! Panic-guarded C-ABI JSON bridge (`seaow_c_*`) backed by an opaque handle table and the
//! process-wide `Weak<FfiSeaowRuntime>` registry.
//!
//! All five exported `extern "C"` symbols catch Rust panics (`std::panic::catch_unwind`), enforce
//! null-pointer and interior-NUL safety, and emit zero-jargon localized (`"en"` / `"fr"`) JSON
//! envelopes matching `PROJECT.md § Interface Contracts #1`.

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Map, Value};

use crate::error::{contains_jargon_or_sentinel, CoreError};

use super::c_api_dispatch::dispatch_op;
use super::c_api_helpers::try_dispatch_pure_helper;
use super::runtime::FfiSeaowRuntime;
use super::runtime_types::FfiCoreError;

static HANDLE_TABLE: OnceLock<Mutex<HashMap<usize, Arc<FfiSeaowRuntime>>>> = OnceLock::new();
static NEXT_HANDLE_ID: AtomicUsize = AtomicUsize::new(1);

fn handle_table() -> &'static Mutex<HashMap<usize, Arc<FfiSeaowRuntime>>> {
    HANDLE_TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn insert_handle(runtime: Arc<FfiSeaowRuntime>) -> usize {
    let mut table = handle_table().lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let candidate = NEXT_HANDLE_ID.fetch_add(1, Ordering::Relaxed);
        if candidate != 0 && !table.contains_key(&candidate) {
            table.insert(candidate, runtime);
            return candidate;
        }
    }
}

fn clone_handle(handle: usize) -> Option<Arc<FfiSeaowRuntime>> {
    if handle == 0 {
        return None;
    }
    let table = handle_table().lock().unwrap_or_else(|e| e.into_inner());
    table.get(&handle).cloned()
}

#[cfg(test)]
pub(crate) fn lookup_handle_for_test(handle: usize) -> Option<Arc<FfiSeaowRuntime>> {
    clone_handle(handle)
}

enum CStrInput<'a> {
    Null,
    Valid(&'a str),
    InvalidUtf8,
}

unsafe fn read_c_str<'a>(ptr: *const c_char) -> CStrInput<'a> {
    if ptr.is_null() {
        return CStrInput::Null;
    }
    match CStr::from_ptr(ptr).to_str() {
        Ok(s) => CStrInput::Valid(s),
        Err(_) => CStrInput::InvalidUtf8,
    }
}

fn into_c_string_ptr(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(nul_err) => {
            let sanitized: Vec<u8> = nul_err
                .into_vec()
                .into_iter()
                .filter(|&b| b != 0)
                .collect();
            CString::new(sanitized).unwrap_or_default().into_raw()
        }
    }
}

fn clean_reason(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || contains_jargon_or_sentinel(trimmed) {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn ffi_error_to_core_error(err: &FfiCoreError) -> CoreError {
    match err {
        FfiCoreError::SignInRequired { reason } => {
            CoreError::SignInRequired(clean_reason(reason, "Please sign in to continue."))
        }
        FfiCoreError::PremiumRequired { reason } => CoreError::PremiumRequired(clean_reason(
            reason,
            "A YouTube Music Premium subscription is required.",
        )),
        FfiCoreError::AuthRejected { reason } => {
            let cleaned = clean_reason(reason, "Your session has expired. Please sign in again.");
            if cleaned.to_ascii_lowercase().contains("incorrect") {
                CoreError::InvalidCredentials(cleaned)
            } else {
                CoreError::AuthRejected(cleaned)
            }
        }
        FfiCoreError::InvalidArgument { reason } => {
            CoreError::InvalidInput(clean_reason(reason, "Invalid request. Please try again."))
        }
        FfiCoreError::InvalidJson { reason } => {
            CoreError::InvalidInput(clean_reason(reason, "Unable to read the requested data."))
        }
        FfiCoreError::Network { reason } => CoreError::Network(clean_reason(
            reason,
            "Connection unavailable. Check your internet connection and try again.",
        )),
        FfiCoreError::Crypto { reason } => CoreError::AuthRejected(clean_reason(
            reason,
            "Your session has expired. Please sign in again.",
        )),
        FfiCoreError::Runtime { reason } => {
            let trimmed = reason.trim();
            let lower = trimmed.to_ascii_lowercase();
            if lower == "page_unavailable" || lower.contains("this content is unavailable") {
                CoreError::ServiceUnavailable("This content is unavailable right now.".into())
            } else if lower.contains("downloaded")
                || lower.contains("failed to fill whole buffer")
                || lower.contains("unexpected end of file")
            {
                CoreError::Storage(clean_reason(
                    trimmed,
                    "This downloaded track could not be opened. Please download it again.",
                ))
            } else if lower.contains("saved files")
                || lower.contains("storage")
                || lower.contains("os error")
                || lower.contains("no such file or directory")
                || lower.contains("permission denied")
                || lower.contains("is a directory")
                || lower.contains("read-only file system")
                || lower.contains("no space left on device")
                || lower.contains("taste profile")
            {
                CoreError::Storage(clean_reason(
                    trimmed,
                    "Unable to access saved files on this device.",
                ))
            } else if lower.contains("video clip")
                || lower.contains("cancelled")
                || lower.contains("no tracks")
                || lower.contains("this track is unavailable")
            {
                CoreError::PlaybackUnavailable(clean_reason(
                    trimmed,
                    "This track is unavailable right now.",
                ))
            } else {
                CoreError::ServiceUnavailable(clean_reason(
                    trimmed,
                    "Service is temporarily unavailable. Please try again shortly.",
                ))
            }
        }
    }
}

pub(crate) fn encode_error_envelope(err: &FfiCoreError, lang: &str) -> String {
    let mut message = ffi_error_to_core_error(err).user_message(lang);
    if contains_jargon_or_sentinel(&message) {
        message = CoreError::ServiceUnavailable("Something went wrong. Please try again.".into())
            .user_message(lang);
    }
    json!({
        "ok": false,
        "kind": err.kind_name(),
        "message": message,
    })
    .to_string()
}

fn encode_ok_envelope(data: &Value) -> String {
    json!({
        "ok": true,
        "data": data,
    })
    .to_string()
}

fn panic_error_envelope(lang: &str) -> String {
    let message = CoreError::ServiceUnavailable("Something went wrong. Please try again.".into())
        .user_message(lang);
    json!({
        "ok": false,
        "kind": "Runtime",
        "message": message,
    })
    .to_string()
}

/// Runs an invoke closure inside `catch_unwind` and formats either the success JSON envelope or a
/// zero-jargon localized failure envelope.
pub(crate) fn run_guarded_invoke<F>(lang: &str, f: F) -> String
where
    F: FnOnce() -> Result<Value, FfiCoreError>,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(data)) => encode_ok_envelope(&data),
        Ok(Err(err)) => encode_error_envelope(&err, lang),
        Err(_) => panic_error_envelope(lang),
    }
}

fn parse_args_object(raw: CStrInput<'_>) -> Result<Map<String, Value>, FfiCoreError> {
    match raw {
        CStrInput::Null => Ok(Map::new()),
        CStrInput::InvalidUtf8 => Err(FfiCoreError::InvalidJson {
            reason: "Unable to read the requested data.".into(),
        }),
        CStrInput::Valid(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(Map::new());
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(Value::Null) => Ok(Map::new()),
                Ok(Value::Object(map)) => Ok(map),
                _ => Err(FfiCoreError::InvalidJson {
                    reason: "Unable to read the requested data.".into(),
                }),
            }
        }
    }
}

/// Returns a heap-allocated NUL-terminated UTF-8 crate version string.
/// The caller must release the returned pointer using [`seaow_c_free_string`].
#[no_mangle]
pub extern "C" fn seaow_c_version() -> *mut c_char {
    let version = catch_unwind(|| env!("CARGO_PKG_VERSION").to_owned()).unwrap_or_default();
    into_c_string_ptr(version)
}

/// Opens or reuses a process-shared `Arc<FfiSeaowRuntime>` for `(local_dir, config_dir)`.
///
/// Returns an opaque non-zero handle on success, or `0` on failure (writing a heap-allocated JSON
/// error envelope to `*err_out` if `err_out` is non-null). Any string written to `*err_out` must
/// be freed with [`seaow_c_free_string`].
///
/// # Safety
/// - `local_dir` and `config_dir` must be either null or valid NUL-terminated C strings.
/// - `err_out` must be either null or a valid writable aligned pointer to `*mut c_char`.
#[no_mangle]
pub unsafe extern "C" fn seaow_c_open(
    local_dir: *const c_char,
    config_dir: *const c_char,
    err_out: *mut *mut c_char,
) -> usize {
    if !err_out.is_null() {
        *err_out = ptr::null_mut();
    }

    let result = catch_unwind(AssertUnwindSafe(|| {
        let local = match read_c_str(local_dir) {
            CStrInput::Valid(s) => s.to_owned(),
            CStrInput::Null | CStrInput::InvalidUtf8 => {
                return Err(FfiCoreError::InvalidArgument {
                    reason: "Storage folder paths cannot be empty.".into(),
                });
            }
        };
        let config = match read_c_str(config_dir) {
            CStrInput::Valid(s) => s.to_owned(),
            CStrInput::Null | CStrInput::InvalidUtf8 => {
                return Err(FfiCoreError::InvalidArgument {
                    reason: "Storage folder paths cannot be empty.".into(),
                });
            }
        };
        // Open outside the handle-table lock to avoid blocking concurrent handle lookups.
        let runtime = FfiSeaowRuntime::open(local, config)?;
        Ok(insert_handle(runtime))
    }));

    match result {
        Ok(Ok(handle)) => handle,
        Ok(Err(err)) => {
            if !err_out.is_null() {
                *err_out = into_c_string_ptr(encode_error_envelope(&err, "en"));
            }
            0
        }
        Err(_) => {
            if !err_out.is_null() {
                *err_out = into_c_string_ptr(panic_error_envelope("en"));
            }
            0
        }
    }
}

/// Dispatches an operation by name (`op`) with a UTF-8 JSON object (`args_json`, nullable or `{}`).
///
/// Always returns a non-null heap-allocated UTF-8 JSON envelope (`{"ok":true,"data":...}` or
/// `{"ok":false,"kind":"...","message":"..."}`) that must be freed via [`seaow_c_free_string`].
///
/// # Safety
/// - `op` and `args_json` must be either null or valid NUL-terminated C strings.
#[no_mangle]
pub unsafe extern "C" fn seaow_c_invoke(
    handle: usize,
    op: *const c_char,
    args_json: *const c_char,
) -> *mut c_char {
    let envelope = catch_unwind(AssertUnwindSafe(|| {
        let parsed_args = parse_args_object(read_c_str(args_json));
        let lang = parsed_args
            .as_ref()
            .ok()
            .and_then(|map| map.get("lang"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("en")
            .to_owned();

        let op_name = match read_c_str(op) {
            CStrInput::Valid(s) if !s.trim().is_empty() => s.trim(),
            _ => {
                return encode_error_envelope(
                    &FfiCoreError::InvalidArgument {
                        reason: "Invalid request. Please try again.".into(),
                    },
                    &lang,
                );
            }
        };

        let args_map = match parsed_args {
            Ok(map) => map,
            Err(err) => return encode_error_envelope(&err, &lang),
        };

        run_guarded_invoke(&lang, || {
            if let Some(pure_result) = try_dispatch_pure_helper(op_name, &args_map) {
                return pure_result;
            }
            let runtime = if handle == 0 {
                None
            } else {
                let found = clone_handle(handle).ok_or_else(|| FfiCoreError::InvalidArgument {
                    reason: "Audio engine is not ready.".into(),
                })?;
                Some(found)
            };
            dispatch_op(runtime.as_ref(), op_name, &args_map)
        })
    }))
    .unwrap_or_else(|_| panic_error_envelope("en"));

    into_c_string_ptr(envelope)
}

/// Releases one handle-table reference to an `Arc<FfiSeaowRuntime>`.
/// Safe no-op on `0`, unknown handles, or repeated close calls.
#[no_mangle]
pub extern "C" fn seaow_c_close(handle: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if handle == 0 {
            return;
        }
        let removed = {
            let mut table = handle_table().lock().unwrap_or_else(|e| e.into_inner());
            table.remove(&handle)
        };
        // Drop strong Arc strictly outside the handle-table mutex.
        drop(removed);
    }));
}

/// Frees a heap-allocated C string previously returned by `seaow_c_version`, `seaow_c_open`
/// (`*err_out`), or `seaow_c_invoke`. Safe no-op on null pointers.
///
/// # Safety
/// - `ptr` must be either null or a pointer previously allocated by one of the `seaow_c_*` C-ABI
///   functions and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn seaow_c_free_string(ptr: *mut c_char) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if ptr.is_null() {
            return;
        }
        drop(CString::from_raw(ptr));
    }));
}
