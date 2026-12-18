//! Diagnostics: privacy-safe rotating log file (`seaow-music.log`) and diagnostic report.

use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        mpsc::{sync_channel, SyncSender},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use log::{LevelFilter, Log, Metadata, Record};
use serde::Deserialize;
use tauri::{AppHandle, State, WebviewWindow};

use crate::fs_secure;
use crate::paths;
use crate::settings::{Settings, SettingsStore};

const MAX_BYTES: u64 = 1_000_000;
const MAX_MESSAGE: usize = 2000;
const MAX_URL_LEN: usize = 2048;
const TAIL_LINES: usize = 200;
const FILE_NAME: &str = "seaow-music.log";
const RING_BUFFER_CAPACITY: usize = 4096;

/// Keep the network origin useful for troubleshooting, without access signatures, account
/// details, local proxy tokens or track identifiers carried by the rest of a URL.
fn redact_urls(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    loop {
        let next = ["https://", "http://"]
            .into_iter()
            .filter_map(|scheme| lower[cursor..].find(scheme).map(|offset| cursor + offset))
            .min();
        let Some(start) = next else { break };
        out.push_str(&text[cursor..start]);
        let end = text[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`' | '\\'))
            .map_or(text.len(), |offset| start + offset);
        let raw = &text[start..end];
        let url_text = raw.trim_end_matches([')', '}', ',', ';', '.']);
        let url_end = start + url_text.len();
        match reqwest::Url::parse(url_text) {
            Ok(url) if url.host_str().is_some() => {
                out.push_str(&format!(
                    "[{} URL redacted: {}",
                    url.scheme(),
                    url.host_str().unwrap()
                ));
                if let Some(port) = url.port() {
                    out.push_str(&format!(":{port}"));
                }
                out.push(']');
            }
            _ => out.push_str("[URL redacted]"),
        }
        out.push_str(&text[url_end..end]);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}

fn redact_log_message(text: &str) -> String {
    let mut redacted = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let mut line = line.to_owned();
        for (prefix, suffix) in [
            ("[offline] download failed for ", ": "),
            ("[offline] track ", " encrypted and stored "),
        ] {
            if let Some(start) = line.find(prefix).map(|at| at + prefix.len()) {
                if let Some(end) = line[start..].find(suffix).map(|at| start + at) {
                    line.replace_range(start..end, "[redacted]");
                }
            }
        }
        redacted.push_str(&redact_urls(&line));
    }
    redacted
}

fn sanitize_single_line(text: &str) -> String {
    text.chars()
        .take(MAX_MESSAGE)
        .map(|c| if matches!(c, '\r' | '\n') || c.is_control() { ' ' } else { c })
        .collect()
}

/// Validates an external HTTPS URL before passing it to the OS browser launcher.
pub fn validate_external_https_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_URL_LEN
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("invalid url".into());
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| "invalid url".to_owned())?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none_or(|h| h.is_empty())
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("invalid url".into());
    }
    Ok(parsed.to_string())
}

pub fn open_external_https(url: &str) -> Result<(), String> {
    let safe_url = validate_external_https_url(url)?;
    #[cfg(target_os = "android")]
    {
        let _ = safe_url;
        return Err("open_url_desktop_only".into());
    }
    #[cfg(not(target_os = "android"))]
    {
        let opener = if cfg!(windows) {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        Command::new(opener)
            .arg(&safe_url)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

struct LogState {
    buffer: VecDeque<String>,
    flush_waiters: Vec<SyncSender<()>>,
    #[allow(dead_code)]
    test_size: Option<(u64, SyncSender<()>)>,
    shutdown: bool,
}

struct Inner {
    file: File,
    size: u64,
}

pub struct FileLog {
    #[allow(dead_code)]
    path: PathBuf,
    state: Arc<Mutex<LogState>>,
    condvar: Arc<Condvar>,
}

impl FileLog {
    fn open(path: PathBuf) -> io::Result<Self> {
        if let Some(dir) = path.parent() {
            fs_secure::ensure_private_dir(dir)?;
        }

        let state = Arc::new(Mutex::new(LogState {
            buffer: VecDeque::with_capacity(RING_BUFFER_CAPACITY),
            flush_waiters: Vec::new(),
            test_size: None,
            shutdown: false,
        }));
        let condvar = Arc::new(Condvar::new());

        let worker_state = Arc::clone(&state);
        let worker_condvar = Arc::clone(&condvar);
        let worker_path = path.clone();

        std::thread::Builder::new()
            .name("seaow-music-logger".into())
            .spawn(move || {
                let Ok(mut file) = fs_secure::open_private_rw(&worker_path) else {
                    return;
                };
                let size = file.seek(SeekFrom::End(0)).unwrap_or(0);
                let mut inner = Inner { file, size };
                if inner.size > MAX_BYTES {
                    rotate(&worker_path, &mut inner);
                }

                let mut lines = Vec::new();
                let mut last_flush = Instant::now();

                loop {
                    let (flush_waiters, _test_size, should_exit) = {
                        let Ok(mut state) = worker_state.lock() else { break };
                        while state.buffer.is_empty()
                            && state.flush_waiters.is_empty()
                            && state.test_size.is_none()
                            && !state.shutdown
                        {
                            let (guard, timeout_res) = match worker_condvar
                                .wait_timeout(state, Duration::from_millis(500))
                            {
                                Ok(res) => res,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                            state = guard;
                            if timeout_res.timed_out() {
                                break;
                            }
                        }

                        lines.extend(state.buffer.drain(..));
                        let flush_waiters = std::mem::take(&mut state.flush_waiters);
                        let test_size = state.test_size.take();
                        let should_exit = state.shutdown && state.buffer.is_empty();
                        (flush_waiters, test_size, should_exit)
                    };

                    #[cfg(test)]
                    if let Some((sz, ack)) = _test_size {
                        inner.size = sz;
                        let _ = ack.send(());
                    }

                    let wrote = !lines.is_empty();
                    for line in lines.drain(..) {
                        if inner.size > MAX_BYTES {
                            rotate(&worker_path, &mut inner);
                        }
                        if inner.file.write_all(line.as_bytes()).is_ok() {
                            inner.size += line.len() as u64;
                        }
                    }

                    if !flush_waiters.is_empty() {
                        let _ = inner.file.flush();
                        last_flush = Instant::now();
                        for ack in flush_waiters {
                            let _ = ack.send(());
                        }
                    } else if wrote && last_flush.elapsed() >= Duration::from_millis(500) {
                        let _ = inner.file.flush();
                        last_flush = Instant::now();
                    }

                    if should_exit {
                        let _ = inner.file.flush();
                        break;
                    }
                }
            })
            .map_err(io::Error::other)?;

        Ok(Self {
            path,
            state,
            condvar,
        })
    }

    #[cfg(test)]
    fn set_size_for_test(&self, size: u64) {
        let (ack_tx, ack_rx) = sync_channel(0);
        {
            let Ok(mut state) = self.state.lock() else { return };
            state.test_size = Some((size, ack_tx));
            self.condvar.notify_one();
        }
        let _ = ack_rx.recv_timeout(Duration::from_millis(500));
    }
}

impl Drop for FileLog {
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.lock() {
            state.shutdown = true;
            self.condvar.notify_all();
        }
    }
}

/// Keeps the last full log as `seaow-music.log.1` with `0600` permissions and empties the current one.
fn rotate(path: &Path, inner: &mut Inner) {
    let _ = inner.file.flush();
    let backup = path.with_extension("log.1");
    if fs::copy(path, &backup).is_ok() {
        let _ = fs_secure::set_private_file_permissions(&backup);
    }
    if inner.file.set_len(0).is_ok() && inner.file.seek(SeekFrom::Start(0)).is_ok() {
        inner.size = 0;
    }
}

impl Log for FileLog {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        let line = redact_log_message(&format!(
            "{} {:<5} [{}] {}\n",
            timestamp(SystemTime::now()),
            record.level(),
            record.target(),
            record.args()
        ));

        let mut guard = None;
        for _ in 0..16 {
            if let Ok(g) = self.state.try_lock() {
                guard = Some(g);
                break;
            }
            std::hint::spin_loop();
        }

        if let Some(mut state) = guard.or_else(|| self.state.lock().ok()) {
            if state.buffer.len() >= RING_BUFFER_CAPACITY {
                state.buffer.pop_front();
            }
            state.buffer.push_back(line);
            self.condvar.notify_one();
        }
    }

    fn flush(&self) {
        let (ack_tx, ack_rx) = sync_channel(0);
        {
            let Ok(mut state) = self.state.lock() else { return };
            state.flush_waiters.push(ack_tx);
            self.condvar.notify_one();
        }
        let _ = ack_rx.recv_timeout(Duration::from_millis(500));
    }
}

fn timestamp(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn utc_date_compact() -> String {
    timestamp(SystemTime::now())
        .chars()
        .take(10)
        .filter(|&c| c != '-')
        .collect()
}

pub struct Diagnostics {
    file: PathBuf,
}

pub fn init(app: &AppHandle) -> Diagnostics {
    let dir = paths::app_logs_dir(app);
    let file = dir.join(FILE_NAME);
    if let Ok(logger) = FileLog::open(file.clone()) {
        if log::set_boxed_logger(Box::new(logger)).is_ok() {
            log::set_max_level(LevelFilter::Info);
        }
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!(target: "panic", "{info}");
        previous(info);
    }));
    log::info!("Seaow Music {} started", app.package_info().version);
    Diagnostics { file }
}

fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

fn report(version: &str, webview: &str, settings: &Settings, log_tail: &str) -> String {
    let on = |b: bool| if b { "on" } else { "off" };
    let log_tail = redact_log_message(log_tail);
    format!(
        "Seaow Music {version}\nSystem: {} {}\nWebView: {webview}\nLanguage: {}\nTheme: {}\nDiscord presence: {}\nClose to tray: {}\n\n--- last log lines ---\n{log_tail}\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        settings.locale.as_deref().unwrap_or("system"),
        settings.theme,
        on(settings.discord_presence),
        on(settings.close_to_tray),
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLevel {
    Error,
    Warn,
    Info,
}

#[tauri::command]
pub fn diag_log(caller: WebviewWindow, level: UiLevel, message: String) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    let clean = sanitize_single_line(&message);
    let level = match level {
        UiLevel::Error => log::Level::Error,
        UiLevel::Warn => log::Level::Warn,
        UiLevel::Info => log::Level::Info,
    };
    log::log!(target: "ui", level, "{clean}");
    Ok(())
}

#[tauri::command]
pub fn diag_report(
    app: AppHandle,
    caller: WebviewWindow,
    store: State<'_, SettingsStore>,
    diag: State<'_, Diagnostics>,
) -> Result<String, String> {
    crate::require_main_window(&caller)?;
    log::logger().flush();
    let text = fs::read_to_string(&diag.file).unwrap_or_default();
    let webview = tauri::webview_version().unwrap_or_else(|_| "unknown".into());
    Ok(report(
        &app.package_info().version.to_string(),
        &webview,
        &store.get(),
        &tail(&text, TAIL_LINES),
    ))
}

#[tauri::command]
pub fn diag_open_folder(
    caller: WebviewWindow,
    diag: State<'_, Diagnostics>,
) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    let dir = diag.file.parent().ok_or("no log folder")?;
    fs_secure::ensure_private_dir(dir).map_err(|e| e.to_string())?;
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    Command::new(opener)
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_url(caller: WebviewWindow, url: String) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    open_external_https(&url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn timestamps_are_utc_dates() {
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert_eq!(
            timestamp(UNIX_EPOCH + Duration::from_secs(1_709_210_096)),
            "2024-02-29T12:34:56Z"
        );
        assert_eq!(
            timestamp(UNIX_EPOCH + Duration::from_secs(1_791_553_942)),
            "2026-10-09T13:52:22Z"
        );
    }

    #[test]
    fn external_url_validation_allows_only_clean_https() {
        assert!(validate_external_https_url("https://music.seaow.com/install.sh").is_ok());
        for bad in [
            "http://music.seaow.com/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://user:pass@music.seaow.com/",
            "https://music.seaow.com/a\nb",
            "https://music.seaow.com/a b",
            "",
        ] {
            assert!(validate_external_https_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn sanitize_single_line_blocks_log_forging() {
        let forged = "error\n2026-12-05T00:00:00Z INFO  [auth] forged\r\nline";
        let clean = sanitize_single_line(forged);
        assert!(!clean.contains('\n') && !clean.contains('\r'));
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\nb\nc\nd", 2), "c\nd");
        assert_eq!(tail("a\nb", 10), "a\nb");
        assert_eq!(tail("", 5), "");
    }

    #[test]
    fn urls_lose_credentials_paths_queries_and_proxy_tokens() {
        let text = "échec HTTP 403 for url (https://private-user:password@media.example:8443/videoplayback/track-id?ip=192.0.2.1&sig=private-signature#fragment), local=http://127.0.0.1:31567/stream/private-token/track-id";
        let clean = redact_log_message(text);
        assert!(
            clean.contains("HTTP 403")
                && clean.contains("media.example:8443")
                && clean.contains("127.0.0.1:31567"),
            "{clean}"
        );
        for secret in [
            "private-user",
            "password",
            "track-id",
            "192.0.2.1",
            "private-signature",
            "fragment",
            "private-token",
        ] {
            assert!(!clean.contains(secret), "{secret} leaked: {clean}");
        }
        assert_eq!(redact_log_message(&clean), clean);
    }

    #[test]
    fn report_redacts_historical_download_ids_and_signed_urls() {
        let old_log = "WARN [offline] download failed for private-track: error sending request for url (https://media.example/private-track?sig=private-signature)\nINFO [offline] track private-track encrypted and stored (2048 bytes, lyrics=true)\nWARN update: HTTP 503, installer status 2";
        let clean = report("1.0.0", "155", &Settings::default(), old_log);
        assert!(
            clean.contains("error sending request")
                && clean.contains("2048 bytes")
                && clean.contains("HTTP 503, installer status 2"),
            "{clean}"
        );
        assert!(!clean.contains("private-track") && !clean.contains("private-signature"));
    }

    #[test]
    fn report_has_no_personal_data() {
        let s = Settings {
            recent_searches: vec!["secret search".into()],
            playlist_order: vec!["my-private-playlist".into()],
            ..Default::default()
        };
        let r = report("1.0.0", "123", &s, "line");
        assert!(r.contains("Seaow Music 1.0.0") && r.contains("Discord presence: off") && r.contains("line"));
        assert!(!r.contains("secret search") && !r.contains("my-private-playlist"));
    }

    #[test]
    fn log_file_is_written_and_rotated() {
        let dir = std::env::temp_dir().join(format!("seaow-diag-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join(FILE_NAME);
        let log = FileLog::open(path.clone()).unwrap();
        log.log(
            &Record::builder()
                .args(format_args!("hello"))
                .level(log::Level::Info)
                .target("test")
                .build(),
        );
        log.flush();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("INFO  [test] hello"), "{text}");
        log.set_size_for_test(MAX_BYTES + 1);
        log.log(
            &Record::builder()
                .args(format_args!("after"))
                .level(log::Level::Warn)
                .target("test")
                .build(),
        );
        log.flush();
        let fresh = fs::read_to_string(&path).unwrap();
        assert!(fresh.contains("after") && !fresh.contains("hello"), "{fresh}");
        assert!(fs::read_to_string(path.with_extension("log.1"))
            .unwrap()
            .contains("hello"));
        let _ = fs::remove_dir_all(&dir);
    }
}
