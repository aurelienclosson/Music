//! In-process dynamic FFI loader for `libmpv` (`libmpv-2.dll` on Windows, `libmpv.so.2` / `libmpv.so` on Linux).
//!
//! Enforces strict zero-leak options before `mpv_initialize`:
//! - `config=no` & `load-scripts=no`: `libmpv` never reads or creates `%APPDATA%\mpv` or `~/.config/mpv`.
//! - `ytdl=no`: `libmpv` never invokes `ytdl_hook` or spawns an external `yt-dlp` child process.
//! - `vo=null`, `vid=no`, `force-window=no`: pure headless audio pipeline inside the single OS process.
//! - Registers in-RAM `.seao` v2 streaming (`seao://<track_id>`) via `mpv_stream_cb_add_ro`, adapts
//!   `loadfile` arity across `libmpv` `<= 0.37` (API 2.2) vs `>= 0.38` (API 2.3), and polls
//!   `mpv_wait_event` for start, load, restart, EOF, stop, and failover errors.

use std::ffi::{c_char, c_int, c_ulong, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::Arc;

use libloading::Library;

use crate::runtime::SeaowRuntime;

use super::seao_stream::{
    seao_open_ro, seao_protocol_scheme, MpvStreamCbOpenRoFn, SeaoProtocolContext,
};

pub type MpvHandle = *mut c_void;

/// `MPV_MAKE_VERSION(2, 3)` (mpv 0.38+): `loadfile` gained the 4th positional `index` (`"-1"`).
pub const MPV_API_LOADFILE_INDEX: u64 = (2 << 16) | 3;

const MPV_ERROR_OPTION_NOT_FOUND: c_int = -5;

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_START_FILE: c_int = 6;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_FILE_LOADED: c_int = 8;
const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;

const MPV_END_FILE_REASON_EOF: c_int = 0;
const MPV_END_FILE_REASON_STOP: c_int = 2;
const MPV_END_FILE_REASON_ERROR: c_int = 4;

/// Dynamic library filenames probed per target platform.
#[cfg(target_os = "windows")]
pub const MPV_LIBRARY_NAMES: &[&str] = &["libmpv-2.dll", "mpv-2.dll"];

#[cfg(target_os = "linux")]
pub const MPV_LIBRARY_NAMES: &[&str] = &["libmpv.so.2", "libmpv.so"];

/// High-level lifecycle events drained non-blockingly from `mpv_wait_event`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MpvPolledEvent {
    StartFile,
    FileLoaded,
    PlaybackRestart,
    EndFileEof,
    EndFileStop,
    EndFileError(i32),
}

#[repr(C)]
struct MpvEventRaw {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFileRaw {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
}

/// Returns `true` when `libmpv` expects the mpv 0.38+ 5-argument `loadfile` (`index = "-1"`).
pub const fn loadfile_uses_index_arg(api_version: u64) -> bool {
    api_version >= MPV_API_LOADFILE_INDEX
}

/// Returns the hardened 30-entry zero-leak `libmpv` initialization option table.
pub fn zero_leak_mpv_options() -> Vec<(&'static str, &'static str)> {
    vec![
        ("config", "no"),
        ("load-scripts", "no"),
        ("ytdl", "no"),
        ("vo", "null"),
        ("vid", "no"),
        ("audio-display", "no"),
        ("force-window", "no"),
        ("osc", "no"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
        ("terminal", "no"),
        ("idle", "yes"),
        ("keep-open", "no"),
        ("audio-client-name", "Seaow Music"),
        ("title", "Seaow Music"),
        ("cache", "yes"),
        ("cache-pause-initial", "no"),
        ("cache-pause-wait", "2.0"),
        ("demuxer-max-bytes", "32MiB"),
        ("demuxer-max-back-bytes", "16MiB"),
        ("demuxer-readahead-secs", "180"),
        ("demuxer-lavf-probesize", "65536"),
        ("demuxer-lavf-analyzeduration", "0.1"),
        ("stream-buffer-size", "262144"),
        ("network-timeout", "15"),
        (
            "stream-lavf-o",
            "reconnect=1,reconnect_streamed=1,reconnect_on_network_error=1,reconnect_delay_max=5",
        ),
        ("audio-stream-silence", "yes"),
        ("gapless-audio", "yes"),
        ("audio-resample-linear", "yes"),
        ("audio-pitch-correction", "yes"),
    ]
}

fn is_optional_stream_tuning_option(key: &str) -> bool {
    matches!(
        key,
        "cache-pause-initial" | "cache-pause-wait" | "stream-lavf-o"
    )
}

/// Builds ordered candidate library paths inside the app bundle (`exe_dir` and `exe_dir/lib`),
/// confined `Seaow/<channel>/bin`, and standard system shared library names.
pub fn candidate_library_paths(confined_bin_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for name in MPV_LIBRARY_NAMES {
                out.push(exe_dir.join(name));
            }
            let bundle_lib = exe_dir.join("lib");
            for name in MPV_LIBRARY_NAMES {
                out.push(bundle_lib.join(name));
            }
        }
    }
    if let Some(bin_dir) = confined_bin_dir {
        for name in MPV_LIBRARY_NAMES {
            out.push(bin_dir.join(name));
        }
    }
    for name in MPV_LIBRARY_NAMES {
        out.push(PathBuf::from(name));
    }
    out
}

/// Scrubs stream URLs (`.googlevideo.com`) and YouTube video IDs (`v=...`) from diagnostic strings.
pub fn scrub_diagnostic(text: &str) -> String {
    let mut words_out = String::with_capacity(text.len());
    for (idx, word) in text.split(' ').enumerate() {
        if idx > 0 {
            words_out.push(' ');
        }
        let is_googlevideo = (word.starts_with("https://") || word.starts_with("http://"))
            && word.contains(".googlevideo.com");
        words_out.push_str(if is_googlevideo {
            "<redacted_stream>"
        } else {
            word
        });
    }
    let mut scrubbed = String::with_capacity(words_out.len());
    let mut rest = words_out.as_str();
    while let Some(pos) = rest.find("v=") {
        scrubbed.push_str(&rest[..pos + 2]);
        rest = &rest[pos + 2..];
        let id_len = rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
            .count();
        if id_len > 0 {
            scrubbed.push('\u{2026}');
        }
        rest = &rest[id_len..];
    }
    scrubbed.push_str(rest);
    scrubbed
}

type StreamCbAddRoFn =
    unsafe extern "C" fn(MpvHandle, *const c_char, *mut c_void, MpvStreamCbOpenRoFn) -> c_int;

struct MpvVtable {
    client_api_version: Option<unsafe extern "C" fn() -> c_ulong>,
    create: unsafe extern "C" fn() -> MpvHandle,
    initialize: unsafe extern "C" fn(MpvHandle) -> c_int,
    set_option_string: unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(MpvHandle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    command: unsafe extern "C" fn(MpvHandle, *const *const c_char) -> c_int,
    wait_event: unsafe extern "C" fn(MpvHandle, f64) -> *mut MpvEventRaw,
    stream_cb_add_ro: Option<StreamCbAddRoFn>,
    terminate_destroy: unsafe extern "C" fn(MpvHandle),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    _library: Library,
}

/// Safe RAII wrapper around an in-process `libmpv` client handle.
pub struct MpvClient {
    vtable: MpvVtable,
    handle: MpvHandle,
    api_version: u64,
    seao_ctx: Option<NonNull<SeaoProtocolContext>>,
}

// SAFETY: `libmpv` client handles are thread-safe by specification (`mpv/client.h`).
unsafe impl Send for MpvClient {}
unsafe impl Sync for MpvClient {}

impl Drop for MpvClient {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was created by `mpv_create` and is destroyed strictly before
            // `seao_ctx` is reclaimed, guaranteeing `libmpv` never invokes `seao_open_ro` after teardown.
            unsafe { (self.vtable.terminate_destroy)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
        if let Some(ptr) = self.seao_ctx.take() {
            // SAFETY: Reclaims the exact `Box<SeaoProtocolContext>` allocated in
            // `register_seao_protocol` strictly after `mpv_terminate_destroy` completes.
            drop(unsafe { Box::from_raw(ptr.as_ptr()) });
        }
    }
}

fn to_cstring(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| "FFI string contains interior NUL byte".to_owned())
}

impl MpvClient {
    /// Attempts to dynamically load `libmpv` and initialize an isolated zero-leak audio client.
    pub fn try_load(confined_bin_dir: Option<&Path>) -> Result<Self, String> {
        #[cfg(test)]
        let env_ao = std::env::var("SEAOW_MPV_AO")
            .ok()
            .filter(|v| !v.trim().is_empty());
        #[cfg(not(test))]
        let env_ao: Option<String> = None;
        Self::try_load_with_ao(confined_bin_dir, env_ao.as_deref())
    }

    /// Loads `libmpv` with an optional audio output driver override (e.g., `Some("null")` in tests).
    pub fn try_load_with_ao(
        confined_bin_dir: Option<&Path>,
        ao_override: Option<&str>,
    ) -> Result<Self, String> {
        let mut last_err = String::from("no libmpv candidate found");
        let mut loaded_lib: Option<Library> = None;

        for candidate in candidate_library_paths(confined_bin_dir) {
            // SAFETY: Dynamically loads standard `libmpv` shared library without executing untrusted paths.
            match unsafe { Library::new(&candidate) } {
                Ok(lib) => {
                    loaded_lib = Some(lib);
                    break;
                }
                Err(err) => {
                    last_err = format!("{}: {err}", candidate.display());
                }
            }
        }

        let library = loaded_lib.ok_or(last_err)?;

        // SAFETY: Resolves stable C ABI symbols exported by `libmpv` v2 (`mpv/client.h`, `mpv/stream_cb.h`).
        let vtable = unsafe {
            let client_api_version = library
                .get::<unsafe extern "C" fn() -> c_ulong>(b"mpv_client_api_version\0")
                .ok()
                .map(|s| *s);
            let create = *library
                .get::<unsafe extern "C" fn() -> MpvHandle>(b"mpv_create\0")
                .map_err(|e| e.to_string())?;
            let initialize = *library
                .get::<unsafe extern "C" fn(MpvHandle) -> c_int>(b"mpv_initialize\0")
                .map_err(|e| e.to_string())?;
            let set_option_string = *library
                .get::<unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int>(
                    b"mpv_set_option_string\0",
                )
                .map_err(|e| e.to_string())?;
            let set_property_string = *library
                .get::<unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int>(
                    b"mpv_set_property_string\0",
                )
                .map_err(|e| e.to_string())?;
            let get_property_string = *library
                .get::<unsafe extern "C" fn(MpvHandle, *const c_char) -> *mut c_char>(
                    b"mpv_get_property_string\0",
                )
                .map_err(|e| e.to_string())?;
            let free = *library
                .get::<unsafe extern "C" fn(*mut c_void)>(b"mpv_free\0")
                .map_err(|e| e.to_string())?;
            let command = *library
                .get::<unsafe extern "C" fn(MpvHandle, *const *const c_char) -> c_int>(
                    b"mpv_command\0",
                )
                .map_err(|e| e.to_string())?;
            let wait_event = *library
                .get::<unsafe extern "C" fn(MpvHandle, f64) -> *mut MpvEventRaw>(
                    b"mpv_wait_event\0",
                )
                .map_err(|e| e.to_string())?;
            let stream_cb_add_ro = library
                .get::<StreamCbAddRoFn>(b"mpv_stream_cb_add_ro\0")
                .ok()
                .map(|s| *s);
            let terminate_destroy = *library
                .get::<unsafe extern "C" fn(MpvHandle)>(b"mpv_terminate_destroy\0")
                .map_err(|e| e.to_string())?;
            let error_string = *library
                .get::<unsafe extern "C" fn(c_int) -> *const c_char>(b"mpv_error_string\0")
                .map_err(|e| e.to_string())?;

            MpvVtable {
                client_api_version,
                create,
                initialize,
                set_option_string,
                set_property_string,
                get_property_string,
                free,
                command,
                wait_event,
                stream_cb_add_ro,
                terminate_destroy,
                error_string,
                _library: library,
            }
        };

        // SAFETY: `mpv_client_api_version` is a pure query returning packed `(major << 16) | minor`.
        #[allow(clippy::useless_conversion)]
        let api_version = vtable
            .client_api_version
            .map_or(0, |f| u64::from(unsafe { f() }));

        // SAFETY: Creates a fresh uninitialized `mpv_handle`.
        let handle = unsafe { (vtable.create)() };
        if handle.is_null() {
            return Err("mpv_create returned null handle".into());
        }

        let client = Self {
            vtable,
            handle,
            api_version,
            seao_ctx: None,
        };

        // Apply every zero-leak option strictly BEFORE `mpv_initialize`.
        for (key, value) in zero_leak_mpv_options() {
            let rc = client.set_option_raw(key, value)?;
            if rc < 0 {
                if rc == MPV_ERROR_OPTION_NOT_FOUND && is_optional_stream_tuning_option(key) {
                    log::warn!("libmpv skipped unsupported tuning option {key}");
                } else {
                    client.check_status(rc, key)?;
                }
            }
        }
        if let Some(ao) = ao_override.map(str::trim).filter(|s| !s.is_empty()) {
            client.set_option("ao", ao)?;
        }

        // SAFETY: `client.handle` is valid and all pre-init options are applied.
        let rc = unsafe { (client.vtable.initialize)(client.handle) };
        client.check_status(rc, "mpv_initialize")?;
        Ok(client)
    }

    /// Registers the in-RAM `seao://` custom read-only stream protocol backed by `runtime`.
    pub fn register_seao_protocol(&mut self, runtime: Arc<SeaowRuntime>) -> Result<(), String> {
        if self.seao_ctx.is_some() {
            return Ok(());
        }
        let add_ro = self
            .vtable
            .stream_cb_add_ro
            .ok_or_else(|| "libmpv does not export mpv_stream_cb_add_ro".to_owned())?;
        let proto = to_cstring(seao_protocol_scheme())?;
        let raw_ctx = Box::into_raw(Box::new(SeaoProtocolContext { runtime }));
        // SAFETY: `raw_ctx` is heap-allocated via `Box::into_raw` with stable raw-pointer
        // provenance; reclaimed immediately on error or in `MpvClient::drop` after teardown.
        let rc = unsafe {
            add_ro(
                self.handle,
                proto.as_ptr(),
                raw_ctx.cast::<c_void>(),
                seao_open_ro,
            )
        };
        if let Err(err) = self.check_status(rc, "mpv_stream_cb_add_ro(seao)") {
            // SAFETY: `add_ro` failed so `libmpv` does not retain `raw_ctx`.
            drop(unsafe { Box::from_raw(raw_ctx) });
            return Err(err);
        }
        self.seao_ctx = NonNull::new(raw_ctx);
        Ok(())
    }

    fn check_status(&self, code: c_int, context: &str) -> Result<(), String> {
        if code >= 0 {
            return Ok(());
        }
        // SAFETY: `mpv_error_string` returns a static NUL-terminated ASCII string for any `c_int`.
        let detail = unsafe {
            let ptr = (self.vtable.error_string)(code);
            if ptr.is_null() {
                "unknown mpv error".to_owned()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        };
        Err(format!("{context}: {detail} ({code})"))
    }

    fn set_option_raw(&self, name: &str, value: &str) -> Result<c_int, String> {
        let k = to_cstring(name)?;
        let v = to_cstring(value)?;
        // SAFETY: Both `k` and `v` are valid NUL-terminated CStrings and `self.handle` is live.
        Ok(unsafe { (self.vtable.set_option_string)(self.handle, k.as_ptr(), v.as_ptr()) })
    }

    pub fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let rc = self.set_option_raw(name, value)?;
        self.check_status(rc, name)
    }

    pub fn set_property(&self, name: &str, value: &str) -> Result<(), String> {
        let k = to_cstring(name)?;
        let v = to_cstring(value)?;
        // SAFETY: Both `k` and `v` are valid NUL-terminated CStrings and `self.handle` is initialized.
        let rc = unsafe { (self.vtable.set_property_string)(self.handle, k.as_ptr(), v.as_ptr()) };
        self.check_status(rc, name)
    }

    pub fn get_property(&self, name: &str) -> Option<String> {
        let k = to_cstring(name).ok()?;
        // SAFETY: `mpv_get_property_string` returns a heap string owned by mpv that must be freed via `mpv_free`.
        unsafe {
            let ptr = (self.vtable.get_property_string)(self.handle, k.as_ptr());
            if ptr.is_null() {
                return None;
            }
            let text = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            (self.vtable.free)(ptr.cast::<c_void>());
            Some(text)
        }
    }

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let cstrings: Vec<CString> = args
            .iter()
            .map(|s| to_cstring(s))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        // SAFETY: `ptrs` is a NULL-terminated array of valid C string pointers outlived by `cstrings`.
        let rc = unsafe { (self.vtable.command)(self.handle, ptrs.as_ptr()) };
        self.check_status(rc, "mpv_command")
    }

    /// Loads `stream_url` with optional per-stream HTTP `user-agent`, optional `start_seconds`,
    /// and mpv 0.37 vs >= 0.38 `loadfile` arity adaptation (`ytdl=no` enforced on every load).
    pub fn load_url_with_options(
        &self,
        stream_url: &str,
        user_agent: Option<&str>,
        start_seconds: Option<f64>,
    ) -> Result<(), String> {
        if let Some(ua) = user_agent.filter(|s| !s.trim().is_empty()) {
            let _ = self.set_property("user-agent", ua.trim());
        }
        let opts = match start_seconds.filter(|s| s.is_finite() && *s > 0.0) {
            Some(start) => format!("ytdl=no,start={start:.3}"),
            None => "ytdl=no".to_owned(),
        };
        if loadfile_uses_index_arg(self.api_version) {
            self.command(&["loadfile", stream_url, "replace", "-1", &opts])
        } else {
            self.command(&["loadfile", stream_url, "replace", &opts])
        }
    }

    /// Convenience wrapper for `load_url_with_options` starting at `0.0`.
    pub fn load_url_with_user_agent(
        &self,
        stream_url: &str,
        user_agent: Option<&str>,
    ) -> Result<(), String> {
        self.load_url_with_options(stream_url, user_agent, None)
    }

    /// Drains queued `libmpv` events non-blockingly (`timeout = 0.0`) up to 64 events per tick.
    pub fn poll_events(&self) -> Vec<MpvPolledEvent> {
        let mut out = Vec::new();
        for _ in 0..64 {
            // SAFETY: `mpv_wait_event(handle, 0.0)` returns a valid pointer owned by mpv until the next call.
            let ev_ptr = unsafe { (self.vtable.wait_event)(self.handle, 0.0) };
            if ev_ptr.is_null() {
                break;
            }
            let ev = unsafe { &*ev_ptr };
            match ev.event_id {
                MPV_EVENT_NONE => break,
                MPV_EVENT_START_FILE => out.push(MpvPolledEvent::StartFile),
                MPV_EVENT_FILE_LOADED => out.push(MpvPolledEvent::FileLoaded),
                MPV_EVENT_PLAYBACK_RESTART => out.push(MpvPolledEvent::PlaybackRestart),
                MPV_EVENT_END_FILE if !ev.data.is_null() => {
                    // SAFETY: For `MPV_EVENT_END_FILE`, `ev.data` points to `mpv_event_end_file`.
                    let end = unsafe { &*(ev.data as *const MpvEventEndFileRaw) };
                    match end.reason {
                        MPV_END_FILE_REASON_EOF => out.push(MpvPolledEvent::EndFileEof),
                        MPV_END_FILE_REASON_STOP => out.push(MpvPolledEvent::EndFileStop),
                        MPV_END_FILE_REASON_ERROR => {
                            out.push(MpvPolledEvent::EndFileError(end.error))
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        out
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), String> {
        self.set_property("pause", if paused { "yes" } else { "no" })
    }

    pub fn set_volume_float(&self, volume: f64, muted: bool) -> Result<(), String> {
        let clamped = if volume.is_finite() {
            volume.clamp(0.0, 100.0)
        } else {
            0.0
        };
        self.set_property("volume", &format!("{clamped:.1}"))?;
        self.set_property("mute", if muted { "yes" } else { "no" })
    }

    pub fn seek_seconds(&self, position_secs: f64) -> Result<(), String> {
        let clamped = if position_secs.is_finite() {
            position_secs.max(0.0)
        } else {
            0.0
        };
        self.command(&["seek", &format!("{clamped:.3}"), "absolute"])
    }

    pub fn set_audio_filter(&self, filter_chain: &str) -> Result<(), String> {
        self.set_property("af", filter_chain)
    }

    pub fn stop(&self) -> Result<(), String> {
        self.command(&["stop"])
    }

    pub fn position_seconds(&self) -> Option<f64> {
        self.get_property("time-pos")?.parse::<f64>().ok()
    }

    pub fn duration_seconds(&self) -> Option<f64> {
        self.get_property("duration")?
            .parse::<f64>()
            .ok()
            .filter(|d| d.is_finite() && *d > 0.5)
    }

    pub fn is_eof_reached(&self) -> bool {
        self.get_property("eof-reached").as_deref() == Some("yes")
    }

    pub fn is_paused_for_cache(&self) -> bool {
        self.get_property("paused-for-cache").as_deref() == Some("yes")
    }
}
