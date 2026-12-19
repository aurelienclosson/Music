//! Finding the audio stream of a track before it is needed.
//!
//! The stream address of a track comes from `native.rs` (one request and a warm solver: a fraction
//! of a second) and, if that fails, from yt-dlp, which takes four to five seconds (it reads the page,
//! asks YouTube Music for the formats and solves the JavaScript challenge that protects them).
//! Seaow Music runs the lookup itself instead of leaving it to mpv, and keeps the addresses it finds:
//!
//! - the next tracks of the queue and the first ones of the page on screen (and the one under the
//!   pointer) use the direct native lookup in the background, at most four at a time. Speculation
//!   never queues a slow yt-dlp fallback ahead of an actual playback request;
//! - an address is reused until shortly before it expires; two requests for the same track share
//!   one yt-dlp run;
//! - an address that mpv could not play is forgotten, and signing out forgets them all.
//!
//! Nothing here logs what is played: no ids, no addresses.

use std::{
    collections::HashMap,
    future::Future,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tokio::sync::{watch, OnceCell, Semaphore};

use crate::audio::Quality;
use crate::native::Native;

/// How many tracks are kept.
const MAX_ENTRIES: usize = 160;
/// Resolutions allowed to run in the background at the same time.
const BACKGROUND: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(45);
/// An address is dropped this many seconds before it expires.
const MARGIN: u64 = 300;
/// Used when the address does not say when it expires.
const DEFAULT_LIFETIME: u64 = 2 * 3600;

/// Where to find what yt-dlp needs.
#[derive(Clone, Debug)]
pub struct Tools {
    pub ytdlp: Option<PathBuf>,
    pub deno: Option<PathBuf>,
    pub cookies: Option<PathBuf>,
}

/// A playable address, and the browser identity it was obtained with.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub url: String,
    pub user_agent: Option<String>,
    expires_at: u64,
    /// Address that registers a play in the account's history once the track has been listened to.
    pub ping: Option<String>,
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Stream {
    pub(crate) fn new(url: String, user_agent: Option<String>, expires_at: u64, ping: Option<String>) -> Self {
        Self { url, user_agent, expires_at, ping }
    }

    fn is_fresh(&self) -> bool {
        self.expires_at > now() + MARGIN
    }
}

/// The `expire` parameter of a stream address (seconds since 1970).
pub(crate) fn expiry_of(url: &str) -> Option<u64> {
    reqwest::Url::parse(url).ok()?.query_pairs()
        .find(|(key, _)| key == "expire")?
        .1.parse().ok()
}

/// yt-dlp prints the address, then the user agent.
fn parse_output(stdout: &str) -> Option<Stream> {
    let mut lines = stdout.lines().map(str::trim).filter(|l| !l.is_empty());
    let url = lines.find(|l| l.starts_with("https://"))?.to_owned();
    let user_agent = lines.next().filter(|l| *l != "NA" && !l.starts_with("https://")).map(str::to_owned);
    let expires_at = expiry_of(&url).unwrap_or_else(|| now() + DEFAULT_LIFETIME);
    Some(Stream { url, user_agent, expires_at, ping: None })
}

/// The command line: audio only, the YouTube Music web client (the others only cost time), the
/// account's cookies for Premium quality and a JavaScript runtime for the challenge.
fn arguments(id: &str, tools: &Tools, quality: Quality) -> Vec<String> {
    arguments_for_client(id, tools, quality, Some("youtube:player_client=web_music"))
}

fn arguments_for_client(id: &str, tools: &Tools, quality: Quality, extractor_args: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = [
        "--ignore-config",
        "--no-cache-dir",
        "--no-warnings",
        "--no-playlist",
        "-f",
        quality.ytdlp_format(),
    ]
    .map(str::to_owned)
    .into();
    if let Some(ext) = extractor_args {
        args.push("--extractor-args".into());
        args.push(ext.to_owned());
    }
    args.extend(["--print", "url", "--print", "%(http_headers.User-Agent)s"].map(str::to_owned));
    if let Some(cookies) = &tools.cookies {
        args.push("--cookies".into());
        args.push(cookies.to_string_lossy().into_owned());
    }
    if let Some(deno) = &tools.deno {
        args.push("--js-runtimes".into());
        args.push(format!("deno:{}", deno.to_string_lossy()));
    }
    args.push(format!("https://music.youtube.com/watch?v={id}"));
    args
}

fn build_ytdlp_command(ytdlp: &std::path::Path, args: Vec<String>) -> Command {
    let mut command = Command::new(ytdlp);
    command
        .args(args)
        .env("NO_UPDATE_CHECK", "1")
        .env("DENO_NO_UPDATE_CHECK", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(local_dir) = crate::paths::local_app_dir() {
        command.env("DENO_DIR", local_dir.join("native").join("deno_cache"));
    }
    command
}

fn run_ytdlp(id: &str, tools: &Tools, quality: Quality) -> Result<Stream, String> {
    let started = Instant::now();
    match run_ytdlp_with_args(tools, arguments(id, tools, quality)) {
        Ok(stream) => Ok(stream),
        Err(first_err) if !first_err.starts_with("yt-dlp could not start:") && !first_err.contains("timed out") && started.elapsed() < Duration::from_secs(20) => {
            log::info!("yt-dlp web_music failed ({first_err}); retrying with default client fallback");
            run_ytdlp_with_args(tools, arguments_for_client(id, tools, quality, None)).map_err(|_| first_err)
        }
        Err(err) => Err(err),
    }
}

fn run_ytdlp_with_args(tools: &Tools, args: Vec<String>) -> Result<Stream, String> {
    let ytdlp = tools.ytdlp.as_ref().ok_or_else(|| "yt-dlp not available".to_owned())?;
    let mut command = build_ytdlp_command(ytdlp, args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        extern "C" {
            fn setpgid(pid: i32, pgid: i32) -> i32;
        }
        // Place yt-dlp and its deno subprocesses in their own process group so timeout kills the entire tree.
        unsafe {
            command.pre_exec(|| {
                let _ = setpgid(0, 0);
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up for every track.
        command.creation_flags(0x0800_0000);
    }
    let started = Instant::now();
    let child = command.spawn().map_err(|e| format!("yt-dlp could not start: {e}"))?;
    let pid = child.id();
    // yt-dlp that never answers must not hold a track forever.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let output = match rx.recv_timeout(TIMEOUT) {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => return Err(format!("yt-dlp failed: {e}")),
        Err(_) => {
            kill(pid);
            return Err("yt-dlp timed out".into());
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    match parse_output(&stdout) {
        Some(stream) if output.status.success() => {
            log::info!("stream found in {} ms", started.elapsed().as_millis());
            Ok(stream)
        }
        _ => {
            let reason = String::from_utf8_lossy(&output.stderr).lines().rev().find(|l| !l.trim().is_empty()).map(|l| crate::player::scrub(&l.chars().take(200).collect::<String>())).unwrap_or_default();
            Err(format!("yt-dlp found no stream ({}): {reason}", output.status))
        }
    }
}

#[cfg(windows)]
fn kill(pid: u32) {
    use std::os::windows::process::CommandExt;
    let _ = Command::new("taskkill").args(["/F", "/T", "/PID", &pid.to_string()]).creation_flags(0x0800_0000).status();
}

#[cfg(unix)]
fn kill(pid: u32) {
    extern "C" {
        #[link_name = "kill"]
        fn posix_kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    if let Ok(pgid) = i32::try_from(pid) {
        if pgid > 0 {
            unsafe {
                // Kill the entire process group first (yt-dlp + deno grandchildren), then fallback to pid.
                let _ = posix_kill(-pgid, SIGKILL);
                let _ = posix_kill(pgid, SIGKILL);
            }
        }
    }
}

#[cfg(not(any(windows, unix)))]
fn kill(pid: u32) {
    let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
}

#[derive(Clone)]
struct CacheEntry {
    cell: Arc<OnceCell<Stream>>,
    last_accessed: Instant,
    /// A failed initializer is retryable, while its cell remains shared with existing waiters.
    retryable: bool,
    /// An earlier failed initializer must not reclassify a newer foreground initializer as idle.
    attempt: u64,
}

pub struct Resolver {
    cells: Mutex<HashMap<String, CacheEntry>>,
    background: Arc<Semaphore>,
    ytdlp_lock: Arc<Semaphore>,
    native: Arc<Native>,
    /// The quality asked for: the addresses kept belong to it.
    quality: Mutex<Quality>,
    /// Cancels speculative work when its account or requested quality is no longer current.
    prefetch_epoch: watch::Sender<u64>,
}

impl Resolver {
    pub fn new(native: Arc<Native>) -> Self {
        let (prefetch_epoch, _) = watch::channel(0);
        Self {
            cells: Mutex::new(HashMap::new()),
            background: Arc::new(Semaphore::new(BACKGROUND)),
            ytdlp_lock: Arc::new(Semaphore::new(1)),
            native,
            quality: Mutex::new(Quality::High),
            prefetch_epoch,
        }
    }

    fn quality(&self) -> Quality {
        *self.quality.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes the quality of the streams. The addresses already found are of the old one: they are forgotten.
    pub fn set_quality(&self, quality: Quality) {
        let mut current = self.quality.lock().unwrap_or_else(|e| e.into_inner());
        if *current != quality {
            *current = quality;
            let mut cells = self.lock();
            cells.clear();
            self.prefetch_epoch.send_modify(|epoch| *epoch = epoch.wrapping_add(1));
        }
    }

    pub fn native(&self) -> &Arc<Native> {
        &self.native
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, CacheEntry>> {
        self.cells.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The place where the stream of `id` is (or will be) kept; an expired one is replaced.
    fn cell(&self, id: &str) -> Arc<OnceCell<Stream>> {
        let mut cells = self.lock();
        if let Some(entry) = cells.get_mut(id) {
            if entry.cell.get().is_none_or(Stream::is_fresh) {
                entry.last_accessed = Instant::now();
                entry.retryable = false;
                return entry.cell.clone();
            }
        }
        // Replacing this expired entry does not consume another cache slot.
        cells.remove(id);
        if cells.len() >= MAX_ENTRIES {
            // 1. Evict any expired entry first
            let expired = cells.iter()
                .find(|(k, e)| k.as_str() != id && ((e.retryable && e.cell.get().is_none()) || e.cell.get().is_some_and(|s| !s.is_fresh())))
                .map(|(k, _)| k.clone());
            if let Some(victim) = expired {
                cells.remove(&victim);
            } else {
                // 2. True LRU: evict the least recently accessed resolved entry
                let lru = cells.iter()
                    .filter(|(k, e)| k.as_str() != id && e.cell.get().is_some())
                    .min_by_key(|(_, e)| e.last_accessed)
                    .map(|(k, _)| k.clone());
                if let Some(victim) = lru {
                    cells.remove(&victim);
                } else {
                    // Every retained cell belongs to a pending lookup. Keep those shared
                    // cells intact, but do not grow the cache without bound for a new id.
                    return Arc::new(OnceCell::new());
                }
            }
        }
        let cell = Arc::new(OnceCell::new());
        cells.insert(id.to_owned(), CacheEntry { cell: cell.clone(), last_accessed: Instant::now(), retryable: false, attempt: 0 });
        cell
    }

    /// The track can start without waiting for yt-dlp.
    pub fn is_ready(&self, id: &str) -> bool {
        let mut cells = self.lock();
        if let Some(entry) = cells.get_mut(id) {
            if entry.cell.get().is_some_and(Stream::is_fresh) {
                entry.last_accessed = Instant::now();
                return true;
            }
        }
        false
    }

    fn is_known(&self, id: &str) -> bool {
        let mut cells = self.lock();
        if let Some(entry) = cells.get_mut(id) {
            if entry.retryable && entry.cell.get().is_none() {
                return false;
            }
            if entry.cell.get().is_none_or(Stream::is_fresh) {
                entry.last_accessed = Instant::now();
                return true;
            }
        }
        false
    }

    /// Whether the retained stream lookup is pending, rather than a retryable failure.
    pub fn is_in_flight(&self, id: &str) -> bool {
        self.lock().get(id).is_some_and(|e| !e.retryable && e.cell.get().is_none())
    }

    /// The stream of a track: kept, being found by someone else, or found now.
    pub async fn resolve(&self, id: &str, tools: Tools) -> Result<Stream, String> {
        let cell = self.cell(id);
        let quality = self.quality();
        self.resolve_using(id, cell, || self.lookup(id, tools, quality)).await
    }

    async fn lookup(&self, id: &str, tools: Tools, quality: Quality) -> Result<Stream, String> {
        let owned = id.to_owned();
        let native = self.native.clone();
        let ytdlp_lock = self.ytdlp_lock.clone();
        match native.resolve(&owned, &tools, quality).await {
            Ok(stream) => Ok(stream),
            Err(why) => {
                if tools.ytdlp.is_none() {
                    #[cfg(target_os = "android")]
                    return Err(format!("direct lookup failed ({why})"));
                    #[cfg(not(target_os = "android"))]
                    return Err(format!("direct lookup failed ({why}) and yt-dlp is unavailable"));
                }
                log::info!("direct lookup failed ({why}), asking yt-dlp");
                let Ok(_permit) = ytdlp_lock.acquire_owned().await else {
                    return Err("resolver shutting down".into());
                };
                tauri::async_runtime::spawn_blocking(move || {
                    let res = run_ytdlp(&owned, &tools, quality);
                    drop(_permit);
                    res
                }).await.map_err(|e| e.to_string())?
            }
        }
    }

    async fn resolve_using<F, Fut>(&self, id: &str, cell: Arc<OnceCell<Stream>>, fetch: F) -> Result<Stream, String>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Stream, String>>,
    {
        let mut attempt = None;
        let initializing_cell = cell.clone();
        let initialization = &mut attempt;
        let found = cell.get_or_try_init(|| async move {
            // A foreground waiter can become the initializer after a speculative miss,
            // without calling cell() again. Keep that active attempt pending and retained.
            {
                let mut cells = self.lock();
                if let Some(entry) = cells.get_mut(id).filter(|entry| Arc::ptr_eq(&entry.cell, &initializing_cell)) {
                    entry.retryable = false;
                    entry.attempt = entry.attempt.wrapping_add(1);
                    *initialization = Some(entry.attempt);
                }
            }
            fetch().await
        }).await.cloned();
        if found.is_err() {
            // Do not remove the cell under a foreground waiter. OnceCell never stores Err,
            // so that waiter can run its own initializer (including its yt-dlp fallback).
            let mut cells = self.lock();
            if let Some(entry) = cells.get_mut(id).filter(|entry| Arc::ptr_eq(&entry.cell, &cell) && Some(entry.attempt) == attempt) {
                entry.retryable = cell.get().is_none();
            }
        }
        found
    }

    fn discard_pending(&self, id: &str, cell: &Arc<OnceCell<Stream>>) {
        let mut cells = self.lock();
        if cell.get().is_none() && cells.get(id).is_some_and(|entry| Arc::ptr_eq(&entry.cell, cell)) {
            cells.remove(id);
        }
    }

    /// Starts native-only upcoming lookups in queue order, at most BACKGROUND at a time.
    /// Interactive resolve() bypasses this background limit and shares its reserved cell.
    pub fn prefetch_many(self: &Arc<Self>, ids: Vec<String>, tools: Tools) {
        // Keep quality selection and reservation together: a change clears/cancels this scope.
        let quality_guard = self.quality.lock().unwrap_or_else(|e| e.into_inner());
        let quality = *quality_guard;
        let native = self.native.clone();
        self.prefetch_using(ids, move |id| {
            let native = native.clone();
            let tools = tools.clone();
            async move { native.resolve(&id, &tools, quality).await }
        });
        drop(quality_guard);
    }

    fn prefetch_using<F, Fut>(self: &Arc<Self>, ids: Vec<String>, fetch: F)
    where
        F: Fn(String) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = Result<Stream, String>> + Send + 'static,
    {
        if ids.is_empty() {
            return;
        }
        let epoch = self.prefetch_epoch.subscribe();
        // Synchronously reserve cells for all uncached IDs.
        // This ensures is_known(&id) is immediately true for all of them,
        // preventing duplicate tasks if user hovers or prefetch is called in rapid succession.
        let mut to_fetch = Vec::with_capacity(ids.len());
        for id in ids {
            if !self.is_known(&id) {
                let cell = self.cell(&id);
                // A full cache of pending work must not grow an unbounded speculative queue.
                if self.lock().get(&id).is_some_and(|entry| Arc::ptr_eq(&entry.cell, &cell)) {
                    to_fetch.push((id, cell));
                }
            }
        }
        if to_fetch.is_empty() {
            return;
        }
        for (id, cell) in to_fetch {
            let this = self.clone();
            let fetch = fetch.clone();
            let mut epoch = epoch.clone();
            tauri::async_runtime::spawn(async move {
                // Cancellation wins over queued/acquired permits and releases running futures.
                let permit = tokio::select! {
                    biased;
                    _ = epoch.changed() => None,
                    result = this.background.clone().acquire_owned() => result.ok(),
                };
                let Some(_permit) = permit else {
                    this.discard_pending(&id, &cell);
                    return;
                };
                tokio::select! {
                    biased;
                    _ = epoch.changed() => { this.discard_pending(&id, &cell); },
                    _ = this.resolve_using(&id, cell.clone(), || fetch(id.clone())) => {},
                }
            });
        }
    }

    /// Finds the stream in the background, behind the others, unless it is already known.
    #[allow(dead_code)]
    pub fn prefetch(self: &Arc<Self>, id: String, tools: Tools) {
        self.prefetch_many(vec![id], tools);
    }

    /// The address did not play: do not offer it again.
    pub fn forget(&self, id: &str) {
        self.lock().remove(id);
    }

    /// Invalidates any cached URL for `id` AND records a playback failure so the next resolution
    /// switches client (`WEB_REMIX` <-> `ANDROID_VR`) cleanly.
    pub fn invalidate_stream(&self, id: &str) {
        self.forget(id);
        self.native.note_playback_failure(id);
    }

    pub fn clear(&self) {
        {
            let mut cells = self.lock();
            cells.clear();
            self.prefetch_epoch.send_modify(|epoch| *epoch = epoch.wrapping_add(1));
        }
        self.native.reset();
    }
}

#[cfg(test)]
mod tests;
