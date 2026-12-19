//! In-process dynamic FFI loader for `libmpv` (`libmpv-2.dll` on Windows, `libmpv.so.2` / `libmpv.so` on Linux).
//!
//! Enforces strict zero-leak options before `mpv_initialize`:
//! - `config=no` & `load-scripts=no`: `libmpv` never reads or creates `%APPDATA%\mpv` or `~/.config/mpv`.
//! - `ytdl=no`: `libmpv` never invokes `ytdl_hook` or spawns an external `yt-dlp` child process.
//! - `vo=null` & `force-window=no`: pure headless audio pipeline inside the single `Seaow Music` OS process.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};

use libloading::Library;

pub type MpvHandle = *mut c_void;

/// Dynamic library filenames probed per target platform.
#[cfg(target_os = "windows")]
pub const MPV_LIBRARY_NAMES: &[&str] = &["libmpv-2.dll", "mpv-2.dll"];

#[cfg(target_os = "linux")]
pub const MPV_LIBRARY_NAMES: &[&str] = &["libmpv.so.2", "libmpv.so"];

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub const MPV_LIBRARY_NAMES: &[&str] = &["libmpv.2.dylib", "libmpv.dylib"];

/// Returns the hardened zero-leak `libmpv` initialization option table.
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

/// Builds ordered candidate library paths inside the app bundle, confined `Seaow/<channel>/bin`,
/// and standard system shared library names (zero external helper tool lookups).
pub fn candidate_library_paths(confined_bin_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for name in MPV_LIBRARY_NAMES {
                out.push(exe_dir.join(name));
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

struct MpvVtable {
    create: unsafe extern "C" fn() -> MpvHandle,
    initialize: unsafe extern "C" fn(MpvHandle) -> c_int,
    set_option_string: unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(MpvHandle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    command: unsafe extern "C" fn(MpvHandle, *const *const c_char) -> c_int,
    terminate_destroy: unsafe extern "C" fn(MpvHandle),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    _library: Library,
}

/// Safe RAII wrapper around an in-process `libmpv` client handle.
pub struct MpvClient {
    vtable: MpvVtable,
    handle: MpvHandle,
}

// SAFETY: `libmpv` client handles are thread-safe by specification (`mpv/client.h`).
unsafe impl Send for MpvClient {}
unsafe impl Sync for MpvClient {}

impl Drop for MpvClient {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was created by `mpv_create` and is destroyed exactly once.
            unsafe { (self.vtable.terminate_destroy)(self.handle) };
        }
    }
}

fn to_cstring(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| "FFI string contains interior NUL byte".to_owned())
}

impl MpvClient {
    /// Attempts to dynamically load `libmpv` and initialize an isolated zero-leak audio client.
    pub fn try_load(confined_bin_dir: Option<&Path>) -> Result<Self, String> {
        let mut last_err = String::from("no libmpv candidate found");
        let mut loaded_lib: Option<Library> = None;

        for candidate in candidate_library_paths(confined_bin_dir) {
            // SAFETY: Dynamically loads the standard `libmpv` shared library without executing untrusted paths.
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

        // SAFETY: Resolves stable C ABI symbols exported by `libmpv` v2 (`mpv/client.h`).
        let vtable = unsafe {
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
            let terminate_destroy = *library
                .get::<unsafe extern "C" fn(MpvHandle)>(b"mpv_terminate_destroy\0")
                .map_err(|e| e.to_string())?;
            let error_string = *library
                .get::<unsafe extern "C" fn(c_int) -> *const c_char>(b"mpv_error_string\0")
                .map_err(|e| e.to_string())?;

            MpvVtable {
                create,
                initialize,
                set_option_string,
                set_property_string,
                get_property_string,
                free,
                command,
                terminate_destroy,
                error_string,
                _library: library,
            }
        };

        // SAFETY: Creates a fresh uninitialized `mpv_handle`.
        let handle = unsafe { (vtable.create)() };
        if handle.is_null() {
            return Err("mpv_create returned null handle".into());
        }

        let client = Self { vtable, handle };

        // Apply every zero-leak option BEFORE `mpv_initialize` so `libmpv` never touches `%APPDATA%\mpv`.
        for (key, value) in zero_leak_mpv_options() {
            client.set_option(key, value)?;
        }

        // SAFETY: `client.handle` is valid and all pre-init options are set.
        let rc = unsafe { (client.vtable.initialize)(client.handle) };
        client.check_status(rc, "mpv_initialize")?;
        Ok(client)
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

    pub fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let k = to_cstring(name)?;
        let v = to_cstring(value)?;
        // SAFETY: Both `k` and `v` are valid NUL-terminated CStrings and `self.handle` is live.
        let rc = unsafe { (self.vtable.set_option_string)(self.handle, k.as_ptr(), v.as_ptr()) };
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
        let cstrings: Vec<CString> = args.iter().map(|s| to_cstring(s)).collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        // SAFETY: `ptrs` is a NULL-terminated array of valid C string pointers outlived by `cstrings`.
        let rc = unsafe { (self.vtable.command)(self.handle, ptrs.as_ptr()) };
        self.check_status(rc, "mpv_command")
    }

    pub fn load_url(&self, stream_url: &str) -> Result<(), String> {
        self.command(&["loadfile", stream_url, "replace"])
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), String> {
        self.set_property("pause", if paused { "yes" } else { "no" })
    }

    pub fn set_volume(&self, volume: u8, muted: bool) -> Result<(), String> {
        self.set_property("volume", &volume.min(100).to_string())?;
        self.set_property("mute", if muted { "yes" } else { "no" })
    }

    pub fn seek_seconds(&self, position_secs: f64) -> Result<(), String> {
        let clamped = position_secs.max(0.0);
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

    /// Switches the in-process `libmpv` video output between headless `vo=null` and an embedded
    /// native OS window surface (`--wid` + `vo=gpu`) without spawning external processes or touching disk.
    pub fn apply_video_surface(&self, surface: &MpvVideoSurfaceConfig) -> Result<(), String> {
        let mut last_res = Ok(());
        for (key, val) in surface.to_mpv_properties() {
            if matches!(key, "wid" | "hwdec" | "keepaspect" | "vo" | "vid") {
                let res = self.set_property(key, &val);
                if matches!(key, "vo" | "vid") {
                    last_res = res;
                }
            }
        }
        last_res
    }
}

/// Zero-leak `libmpv` video output binding descriptor (`vo=null` vs embedded `--wid` + `vo=gpu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MpvVideoSurfaceConfig {
    pub wid: Option<u64>,
    pub vo: &'static str,
    pub vid: &'static str,
}

impl Default for MpvVideoSurfaceConfig {
    fn default() -> Self {
        Self::headless_audio()
    }
}

impl MpvVideoSurfaceConfig {
    /// Default audio-only configuration (`vo=null`, `vid=no`, zero window surface).
    pub const fn headless_audio() -> Self {
        Self {
            wid: None,
            vo: "null",
            vid: "no",
        }
    }

    /// Embedded GPU video output bound to a non-zero native OS window handle (`HWND` or X11 Window ID).
    pub const fn embedded_gpu(wid: u64) -> Option<Self> {
        if wid == 0 {
            None
        } else {
            Some(Self {
                wid: Some(wid),
                vo: "gpu",
                vid: "auto",
            })
        }
    }

    /// Returns the deterministic in-process `libmpv` option/property map (always preserving `config=no` and `ytdl=no`).
    pub fn to_mpv_properties(self) -> Vec<(&'static str, String)> {
        match self.wid {
            Some(wid) => vec![
                ("config", "no".into()),
                ("load-scripts", "no".into()),
                ("ytdl", "no".into()),
                ("force-window", "no".into()),
                ("wid", wid.to_string()),
                ("vo", self.vo.into()),
                ("vid", self.vid.into()),
                ("hwdec", "auto-safe".into()),
                ("keepaspect", "yes".into()),
            ],
            None => vec![
                ("config", "no".into()),
                ("load-scripts", "no".into()),
                ("ytdl", "no".into()),
                ("force-window", "no".into()),
                ("vid", "no".into()),
                ("vo", "null".into()),
            ],
        }
    }
}
