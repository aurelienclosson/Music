//! Dynamic runtime loading and safe wrapper over libmpv's C client API,
//! binary discovery, log scrubbing, stream-tuning options, and file option encoding.

use std::{
    ffi::{c_char, c_int, c_ulong, c_void, CStr, CString},
    path::PathBuf,
};

use libloading::Library;

use crate::paths;

#[cfg(target_os = "windows")]
const LIBRARY: &str = "libmpv-2.dll";
#[cfg(target_os = "linux")]
const LIBRARY: &str = "libmpv.so.2";
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
const LIBRARY: &str = "libmpv.dylib";

#[cfg(target_os = "windows")]
pub(super) const YTDLP: &str = "yt-dlp.exe";
#[cfg(not(target_os = "windows"))]
pub(super) const YTDLP: &str = "yt-dlp";

/// The JavaScript runtime yt-dlp needs to solve YouTube's challenges once signed in (without it, no audio format is offered).
#[cfg(target_os = "windows")]
pub(super) const DENO: &str = "deno.exe";
#[cfg(not(target_os = "windows"))]
pub(super) const DENO: &str = "deno";

// Values from mpv/client.h.
/// `MPV_MAKE_VERSION(2, 3)` (mpv 0.38+): `loadfile` gained the 4th positional `index` argument (`"-1"`).
pub(super) const MPV_API_LOADFILE_INDEX: u64 = (2 << 16) | 3;
pub(super) const FORMAT_FLAG: c_int = 3;
pub(super) const FORMAT_DOUBLE: c_int = 5;
pub(super) const EVENT_NONE: c_int = 0;
pub(super) const EVENT_SHUTDOWN: c_int = 1;
pub(super) const EVENT_LOG_MESSAGE: c_int = 2;
pub(super) const EVENT_START_FILE: c_int = 6;
pub(super) const EVENT_END_FILE: c_int = 7;
pub(super) const EVENT_FILE_LOADED: c_int = 8;
pub(super) const EVENT_PROPERTY_CHANGE: c_int = 22;
pub(super) const END_EOF: c_int = 0;
pub(super) const END_ERROR: c_int = 4;

pub(super) type Handle = *mut c_void;

#[repr(C)]
pub(super) struct MpvEvent {
    pub(super) id: c_int,
    pub(super) error: c_int,
    pub(super) reply_userdata: u64,
    pub(super) data: *mut c_void,
}

#[repr(C)]
pub(super) struct MpvProperty {
    pub(super) name: *const c_char,
    pub(super) format: c_int,
    pub(super) data: *mut c_void,
}

#[repr(C)]
pub(super) struct MpvEndFile {
    pub(super) reason: c_int,
    pub(super) error: c_int,
}

#[repr(C)]
pub(super) struct MpvLogMessage {
    pub(super) prefix: *const c_char,
    pub(super) level: *const c_char,
    pub(super) text: *const c_char,
}

pub(super) struct Api {
    client_api_version: unsafe extern "C" fn() -> c_ulong,
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    command: unsafe extern "C" fn(Handle, *const *const c_char) -> c_int,
    observe_property: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int,
    request_log_messages: unsafe extern "C" fn(Handle, *const c_char) -> c_int,
    pub(super) wait_event: unsafe extern "C" fn(Handle, f64) -> *mut MpvEvent,
    terminate_destroy: unsafe extern "C" fn(Handle),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    /// Keeps the library mapped for as long as the function pointers above exist.
    _library: Library,
}

pub(super) struct Engine {
    pub(super) api: Api,
    pub(super) handle: Handle,
    api_version: u64,
}

// libmpv's client API may be called from any thread.
unsafe impl Send for Engine {}
unsafe impl Sync for Engine {}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { (self.api.terminate_destroy)(self.handle) };
    }
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

/// Where to look for a helper file: next to Seaow Music, in `paths::app_local_data_dir()/bin`, in the package folder, or in system PATH.
/// Environment overrides (`SEAOW_LIBMPV`, `SEAOW_YTDLP`, `SEAOW_DENO`) are honored in debug/test builds only.
pub(super) fn candidates(file: &str, env: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if cfg!(any(debug_assertions, test)) {
        if let Some(p) = std::env::var_os(env) {
            found.push(PathBuf::from(p));
        }
    }
    if let Some(dir) = exe_dir() {
        found.push(dir.join(file));
        found.push(dir.join("mpv").join(file));
    }
    if let Some(local) = paths::local_app_dir() {
        found.push(local.join("bin").join(file));
        found.push(local.join("bin").join("mpv").join(file));
    }
    if let Some(pkg) = crate::saved_package_dir() {
        found.push(pkg.join(file));
        found.push(pkg.join("mpv").join(file));
    } else if let Some(pkg) = std::env::var_os("SEAOW_PACKAGE_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
    {
        found.push(pkg.join(file));
        found.push(pkg.join("mpv").join(file));
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(dir) = exe_dir() {
            if let Some(prefix) = dir.parent() {
                found.push(prefix.join("lib/Seaow Music").join(file));
                found.push(prefix.join("lib/seaow-music").join(file));
            }
        }
        for sys_dir in [
            "/usr/lib/Seaow Music",
            "/usr/lib/seaow-music",
            "/usr/share/seaow-music",
            "/usr/local/bin",
            "/usr/bin",
        ] {
            found.push(PathBuf::from(sys_dir).join(file));
        }
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            found.push(home.join(".deno/bin").join(file));
            found.push(home.join(".local/bin").join(file));
        }
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                found.push(dir.join(file));
            }
        }
    }
    found
}

fn cstr(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| "text contains a NUL byte".to_owned())
}

/// Removes video ids and stream addresses from text coming from mpv before it is written to the
/// log: what someone plays (and the address it is played from, which carries the IP address) does
/// not belong there.
pub(crate) fn scrub(text: &str) -> String {
    let mut hidden = String::with_capacity(text.len());
    for (i, word) in text.split(' ').enumerate() {
        if i > 0 {
            hidden.push(' ');
        }
        let is_stream = (word.starts_with("https://") || word.starts_with("http://"))
            && word.contains(".googlevideo.com");
        hidden.push_str(if is_stream { "<stream address>" } else { word });
    }
    let text = hidden.as_str();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("v=") {
        out.push_str(&rest[..i + 2]);
        rest = &rest[i + 2..];
        let id_len = rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
            .count();
        if id_len > 0 {
            out.push('\u{2026}');
        }
        rest = &rest[id_len..];
    }
    out.push_str(rest);
    out.trim().to_owned()
}

pub(super) fn mpv_base_options() -> Vec<(&'static str, String)> {
    vec![
        ("config", "no".into()),
        ("load-scripts", "no".into()),
        ("audio-display", "no".into()),
        ("force-window", "no".into()),
        ("idle", "yes".into()),
        ("keep-open", "no".into()),
        ("input-default-bindings", "no".into()),
        ("input-vo-keyboard", "no".into()),
        ("osc", "no".into()),
        ("ytdl", "no".into()),
        ("audio-client-name", "Seaow Music".into()),
        // The Windows volume mixer lists the audio session under this title.
        ("title", "Seaow Music${?media-title: - ${media-title}}".into()),
        ("cache", "yes".into()),
        ("demuxer-max-bytes", "32MiB".into()),
        // Keep backward seek buffer in RAM for instant seeking
        ("demuxer-max-back-bytes", "16MiB".into()),
        // Pre-buffer up to 180s inside the 32MiB demuxer cache so full tracks buffer smoothly
        ("demuxer-readahead-secs", "180".into()),
        // Ultra low-latency stream probing for Opus/AAC: default FFmpeg probesize is 5MB and analyzeduration is 5s!
        // YouTube audio formats (WebM/Opus, M4A/AAC) have headers at byte 0. 64KB probesize and 0.1s analyzeduration
        // detect the audio stream instantly on the first network chunk, slashing startup latency by hundreds of milliseconds.
        ("demuxer-lavf-probesize", "65536".into()),
        ("demuxer-lavf-analyzeduration", "0.1".into()),
        // Stream buffer chunks and network timeout
        ("stream-buffer-size", "262144".into()),
        ("network-timeout", "15".into()),
        // Keep WASAPI audio endpoint primed with silence during seek, pause, and EOF to eliminate DAC clicks/pops
        ("audio-stream-silence", "yes".into()),
        // Gapless audio: reuse audio device parameters across tracks even when sample rates differ
        ("gapless-audio", "yes".into()),
        // High quality and efficient linear polyphase resampling interpolation
        ("audio-resample-linear", "yes".into()),
        ("audio-pitch-correction", "yes".into()),
    ]
}

pub(super) fn mpv_stream_tuning_options() -> [(&'static str, &'static str); 3] {
    [
        // Start playback on the very first decoded packet without waiting for initial cache fill.
        ("cache-pause-initial", "no"),
        // After any mid-track underrun, build a >=1.5s cushion before resuming to prevent stutter loops.
        ("cache-pause-wait", "2.0"),
        // Automatically reconnect FFmpeg HTTP streams on transient CDN/edge resets and drops.
        (
            "stream-lavf-o",
            "reconnect=1,reconnect_streamed=1,reconnect_on_network_error=1,reconnect_delay_max=5",
        ),
    ]
}

impl Engine {
    /// wid: the native window to draw a picture into (the video engine). Without it, audio only.
    pub(super) fn load(wid: Option<isize>) -> Result<Self, String> {
        Self::load_with_ao(wid, None)
    }

    pub(super) fn load_with_ao(
        wid: Option<isize>,
        ao_override: Option<&str>,
    ) -> Result<Self, String> {
        let library = candidates(LIBRARY, "SEAOW_LIBMPV")
            .into_iter()
            .find_map(|p| unsafe { Library::new(&p).ok() })
            .or_else(|| unsafe { Library::new(LIBRARY).ok() })
            .or_else(|| {
                #[cfg(target_os = "linux")]
                {
                    unsafe {
                        Library::new("libmpv.so")
                            .ok()
                            .or_else(|| Library::new("libmpv.so.1").ok())
                    }
                }
                #[cfg(not(target_os = "linux"))]
                {
                    None
                }
            })
            .ok_or_else(|| format!("{LIBRARY} not found"))?;
        macro_rules! sym {
            ($name:literal) => {
                *unsafe { library.get($name) }.map_err(|e| {
                    format!(
                        "{} missing in {LIBRARY}: {e}",
                        String::from_utf8_lossy(&$name[..$name.len() - 1])
                    )
                })?
            };
        }
        let api = Api {
            client_api_version: sym!(b"mpv_client_api_version\0"),
            create: sym!(b"mpv_create\0"),
            initialize: sym!(b"mpv_initialize\0"),
            set_option_string: sym!(b"mpv_set_option_string\0"),
            set_property_string: sym!(b"mpv_set_property_string\0"),
            command: sym!(b"mpv_command\0"),
            observe_property: sym!(b"mpv_observe_property\0"),
            request_log_messages: sym!(b"mpv_request_log_messages\0"),
            wait_event: sym!(b"mpv_wait_event\0"),
            terminate_destroy: sym!(b"mpv_terminate_destroy\0"),
            error_string: sym!(b"mpv_error_string\0"),
            _library: library,
        };
        #[allow(clippy::unnecessary_cast)]
        let api_version = unsafe { (api.client_api_version)() } as u64;
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create failed".into());
        }
        let engine = Engine { api, handle, api_version };

        // Audio only, no window, no config files, no external ytdl hook, no on-screen controls: Seaow Music is the interface.
        let mut options = mpv_base_options();
        // Testing hook: SEAOW_MPV_AO=null plays into the void, so tests make no sound.
        if cfg!(any(debug_assertions, test)) {
            if let Some(ao) = ao_override {
                options.push(("ao", ao.to_owned()));
            } else if let Ok(ao) = std::env::var("SEAOW_MPV_AO") {
                options.push(("ao", ao));
            }
        }
        // The picture of a clip is drawn into a window of Seaow Music and driven from Seaow Music, not by mpv's own windowing.
        match wid {
            None => options.push(("vid", "no".into())),
            Some(window) => {
                options.push(("wid", window.to_string()));
                options.push(("input-vo-keyboard", "yes".into()));
                if let Some(local_dir) = paths::local_app_dir() {
                    let conf = local_dir.join("mpv_input.conf");
                    let bindings = "SPACE cycle pause\nMBTN_LEFT cycle pause\nMBTN_LEFT_DBL cycle fullscreen\nf cycle fullscreen\nESC set fullscreen no\nLEFT seek -5\nRIGHT seek 5\nUP ignore\nDOWN ignore\nm ignore\nq ignore\nQ ignore\nCLOSE_WIN ignore\n";
                    if crate::fs_secure::write_private_atomic(&conf, bindings.as_bytes()).is_ok() {
                        options.push(("input-conf", conf.to_string_lossy().into_owned()));
                    }
                }
            }
        }
        for (name, value) in &options {
            engine.set_option(name, value)?;
        }
        for (name, value) in mpv_stream_tuning_options() {
            if let Err(err) = engine.set_option(name, value) {
                log::warn!("mpv optional stream option {name} skipped: {err}");
            }
        }
        if wid.is_some() {
            // Nice to have: an older libmpv that does not know one of them still plays.
            for (name, value) in [
                ("hwdec", "auto-safe"),
                ("keepaspect", "yes"),
                ("background-color", "#000000"),
                ("cursor-autohide", "1500"),
                ("input-cursor", "yes"),
            ] {
                let _ = engine.set_option(name, value);
            }
        }
        let status = unsafe { (engine.api.initialize)(engine.handle) };
        if status < 0 {
            return Err(format!("mpv_initialize failed: {}", engine.error(status)));
        }
        engine.check(unsafe {
            (engine.api.request_log_messages)(engine.handle, cstr("error")?.as_ptr())
        })?;
        for (id, name, format) in [
            (1u64, "time-pos", FORMAT_DOUBLE),
            (2, "duration", FORMAT_DOUBLE),
            (3, "pause", FORMAT_FLAG),
            (4, "paused-for-cache", FORMAT_FLAG),
        ] {
            engine.check(unsafe {
                (engine.api.observe_property)(engine.handle, id, cstr(name)?.as_ptr(), format)
            })?;
        }
        if wid.is_some() {
            engine.check(unsafe {
                (engine.api.observe_property)(
                    engine.handle,
                    5,
                    cstr("fullscreen")?.as_ptr(),
                    FORMAT_FLAG,
                )
            })?;
        }
        Ok(engine)
    }

    pub(super) fn error(&self, code: c_int) -> String {
        let text = unsafe { (self.api.error_string)(code) };
        if text.is_null() {
            return format!("error {code}");
        }
        unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
    }

    fn check(&self, code: c_int) -> Result<(), String> {
        if code < 0 {
            Err(self.error(code))
        } else {
            Ok(())
        }
    }

    fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cstr(name)?, cstr(value)?);
        self.check(unsafe { (self.api.set_option_string)(self.handle, n.as_ptr(), v.as_ptr()) })
            .map_err(|e| format!("option {name}: {e}"))
    }

    pub(super) fn set_property(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cstr(name)?, cstr(value)?);
        self.check(unsafe {
            (self.api.set_property_string)(self.handle, n.as_ptr(), v.as_ptr())
        })
        .map_err(|e| format!("property {name}: {e}"))
    }

    pub(super) fn command(&self, args: &[&str]) -> Result<(), String> {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect::<Result<_, _>>()?;
        let mut pointers: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        pointers.push(std::ptr::null());
        self.check(unsafe { (self.api.command)(self.handle, pointers.as_ptr()) })
            .map_err(|e| format!("{}: {e}", args[0]))
    }

    /// Loads a URL with per-file options using the arity supported by the loaded `libmpv`:
    /// mpv 0.38+ (`client_api_version >= 2.3`) requires the 4th positional `index` (`"-1"`),
    /// whereas mpv <= 0.37 (e.g. Ubuntu 24.04 `libmpv2 0.37.0`, API `2.2`) takes 4 arguments.
    pub(super) fn loadfile(&self, url: &str, mode: &str, options: &str) -> Result<(), String> {
        if loadfile_uses_index_arg(self.api_version) {
            self.command(&["loadfile", url, mode, "-1", options])
        } else {
            self.command(&["loadfile", url, mode, options])
        }
    }
}

pub(super) fn loadfile_uses_index_arg(api_version: u64) -> bool {
    api_version >= MPV_API_LOADFILE_INDEX
}

/// UI volume (0 to 100, linear slider) to mpv's `volume`: a square curve feels even to the ear.
pub(super) fn mpv_volume(volume: f64, muted: bool) -> f64 {
    if muted {
        return 0.0;
    }
    let v = (volume / 100.0).clamp(0.0, 1.0);
    v * v * 100.0
}

/// A YouTube video id: letters, digits, `_` and `-`.
pub(super) fn valid_video_id(id: &str) -> bool {
    (5..=20).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Per-file options for mpv: a list of `name=value` where a value that holds commas is
/// length-prefixed (`%n%`) so that they cannot be mistaken for separators.
/// `title` becomes the media title, which names the audio session in the Windows volume mixer.
pub(super) fn file_options(user_agent: Option<&str>, title: Option<&str>) -> String {
    let mut options = vec!["ytdl=no".to_owned()];
    if let Some(title) = title.map(str::trim).filter(|t| !t.is_empty()) {
        options.push(format!("force-media-title=%{}%{}", title.len(), title));
    }
    if let Some(ua) = user_agent.filter(|u| !u.is_empty()) {
        options.push(format!("user-agent=%{}%{}", ua.len(), ua));
    }
    options.join(",")
}

/// Adds the position a track starts at (when it replaces the same track in another mode).
pub(super) fn with_start(options: String, start: Option<f64>) -> String {
    match start.filter(|s| s.is_finite() && *s > 0.5) {
        Some(seconds) => format!("{options},start={seconds:.2}"),
        None => options,
    }
}

/// Per-file options for a video clip: the user agent, the matching audio stream (when the video is
/// silent), the media title, and the position the audio track was at.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn video_options(
    user_agent: &str,
    audio: Option<&str>,
    title: Option<&str>,
    start: Option<f64>,
) -> String {
    let mut options = file_options(Some(user_agent), title);
    if let Some(url) = audio.filter(|u| !u.is_empty()) {
        options.push_str(&format!(",audio-file=%{}%{}", url.len(), url));
    }
    with_start(options, start)
}

#[cfg(test)]
mod tests {
    use super::{loadfile_uses_index_arg, mpv_base_options, MPV_API_LOADFILE_INDEX};

    #[test]
    fn mpv_base_options_disable_user_config_scripts_and_external_ytdl_hook() {
        let base = mpv_base_options();
        let find_opt = |key: &str| base.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str());
        assert_eq!(find_opt("config"), Some("no"));
        assert_eq!(find_opt("load-scripts"), Some("no"));
        assert_eq!(find_opt("ytdl"), Some("no"));
        assert_eq!(find_opt("ytdl-format"), None);
        assert_eq!(find_opt("script-opts"), None);
    }

    #[test]
    fn loadfile_arity_adapts_at_client_api_2_3_boundary() {
        assert!(!loadfile_uses_index_arg((2 << 16) | 2));
        assert!(!loadfile_uses_index_arg((1 << 16) | 109));
        assert!(loadfile_uses_index_arg(MPV_API_LOADFILE_INDEX));
        assert!(loadfile_uses_index_arg((2 << 16) | 5));
    }
}
