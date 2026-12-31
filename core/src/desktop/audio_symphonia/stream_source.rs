//! Bounded-RAM `symphonia::core::io::MediaSource` implementations for Seaow Music:
//! - [`SeaoMediaSource`]: wraps [`SeaoStreamReader`] for zero-leak in-RAM `.seao` v2 playback
//! - [`HttpRangeMediaSource`]: seekable HTTPS range reader with a strict `4 * 256 KiB = 1 MiB`
//!   LRU page cache, asynchronous next-page prefetching, 3 automatic retries with exponential
//!   backoff on transient errors, and atomic cancellation so track switches never hang.

use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, RANGE, USER_AGENT};
use reqwest::{Client, StatusCode};
use symphonia::core::io::MediaSource;

pub use super::output::SeaoMediaSource;

/// Size of each HTTP range cache page (`256 KiB`, 4x fewer YouTube range requests).
pub const HTTP_PAGE_SIZE: usize = 256 * 1024;
/// Maximum number of cached HTTP pages (`4 * 256 KiB = 1 MiB` hard ceiling).
pub const HTTP_MAX_CACHED_PAGES: usize = 4;
/// Hard byte cap for HTTP range caching (`1 MiB`).
pub const HTTP_MAX_CACHE_BYTES: usize = HTTP_PAGE_SIZE * HTTP_MAX_CACHED_PAGES;
/// Maximum retry attempts on transient network / 5xx HTTP errors.
const HTTP_MAX_RETRIES: usize = 2;
/// Exponential backoff durations between retries (ms).
const RETRY_BACKOFF_MS: [u64; HTTP_MAX_RETRIES] = [120, 350];
/// Maximum time `fetch_page` will wait on an in-flight prefetch before taking over cleanly.
const PREFETCH_WAIT_DEADLINE: Duration = Duration::from_secs(8);

/// Validates that a streaming URL uses HTTPS (or loopback HTTP strictly in unit tests).
pub(crate) fn validate_stream_scheme(url: &str, allow_test_loopback: bool) -> Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|_| "invalid_stream_url".to_owned())?;
    if parsed.scheme().eq_ignore_ascii_case("https") {
        return Ok(());
    }
    if allow_test_loopback && parsed.scheme().eq_ignore_ascii_case("http") {
        if let Some(host) = parsed.host_str() {
            if host == "127.0.0.1" || host == "::1" || host == "[::1]" {
                return Ok(());
            }
        }
    }
    Err("unsupported_stream_scheme".into())
}

/// Parses total entity length from an HTTP `Content-Range: bytes start-end/total` header.
pub(crate) fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total_part) = header_val.rsplit_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok().filter(|&n| n > 0)
}

/// Returns `true` for HTTP statuses that indicate a permanent URL expiration or missing asset
/// (fast-fail to trigger URL refresh instead of waiting through retries).
fn is_non_retryable_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::FORBIDDEN
            | StatusCode::UNAUTHORIZED
            | StatusCode::NOT_FOUND
            | StatusCode::GONE
            | StatusCode::RANGE_NOT_SATISFIABLE
    )
}

struct PageLru {
    pages: HashMap<u64, Arc<[u8]>>,
    order: VecDeque<u64>,
    max_pages: usize,
}

impl PageLru {
    fn new(max_pages: usize) -> Self {
        Self {
            pages: HashMap::with_capacity(max_pages),
            order: VecDeque::with_capacity(max_pages),
            max_pages: max_pages.max(1),
        }
    }

    fn contains(&self, page_idx: u64) -> bool {
        self.pages.contains_key(&page_idx)
    }

    fn get(&mut self, page_idx: u64) -> Option<Arc<[u8]>> {
        if let Some(data) = self.pages.get(&page_idx).cloned() {
            if let Some(pos) = self.order.iter().position(|&k| k == page_idx) {
                self.order.remove(pos);
            }
            self.order.push_back(page_idx);
            Some(data)
        } else {
            None
        }
    }

    fn insert(&mut self, page_idx: u64, data: Vec<u8>) {
        if self.pages.contains_key(&page_idx) {
            if let Some(pos) = self.order.iter().position(|&k| k == page_idx) {
                self.order.remove(pos);
            }
        } else {
            while self.pages.len() >= self.max_pages {
                if let Some(oldest) = self.order.pop_front() {
                    self.pages.remove(&oldest);
                } else {
                    break;
                }
            }
        }
        self.pages.insert(page_idx, Arc::from(data));
        self.order.push_back(page_idx);
    }

    #[cfg(test)]
    pub(crate) fn cached_bytes(&self) -> usize {
        self.pages.values().map(|p| p.len()).sum()
    }
}

struct SharedPageStore {
    cache: PageLru,
    in_flight: Option<u64>,
}

async fn cancellable_backoff_sleep(backoff_ms: u64, cancelled: &AtomicBool) -> bool {
    let mut waited = 0u64;
    while waited < backoff_ms {
        if cancelled.load(Ordering::SeqCst) {
            return true;
        }
        let step = (backoff_ms - waited).min(50);
        tokio::time::sleep(Duration::from_millis(step)).await;
        waited += step;
    }
    cancelled.load(Ordering::SeqCst)
}

async fn await_or_cancelled<T, F>(fut: F, cancelled: &AtomicBool) -> io::Result<T>
where
    F: std::future::Future<Output = T>,
{
    tokio::pin!(fut);
    let mut tick = tokio::time::interval(Duration::from_millis(40));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        tokio::select! {
            biased;
            res = &mut fut => return Ok(res),
            _ = tick.tick() => {}
        }
    }
}

/// Fetches a single byte-range page asynchronously with up to 2 fast retries + backoff,
/// immediate `<= 40 ms` cancellation on track switch, and truncated-page rejection.
async fn fetch_range_page_async(
    client: Client,
    url: String,
    user_agent: Option<String>,
    start: u64,
    end: u64,
    expected_len: Option<usize>,
    cancelled: Arc<AtomicBool>,
) -> io::Result<Vec<u8>> {
    let range_hdr = format!("bytes={start}-{end}");
    let mut last_err: Option<io::Error> = None;

    for attempt in 0..=HTTP_MAX_RETRIES {
        if cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let mut req = client.get(&url).header(RANGE, range_hdr.as_str());
        if let Some(ref agent) = user_agent {
            if !agent.trim().is_empty() {
                req = req.header(USER_AGENT, agent.as_str());
            }
        }
        match await_or_cancelled(req.send(), &cancelled).await? {
            Ok(resp) => {
                let status = resp.status();
                if status == StatusCode::PARTIAL_CONTENT || (status == StatusCode::OK && start == 0) {
                    match await_or_cancelled(resp.bytes(), &cancelled).await? {
                        Ok(data) => {
                            if cancelled.load(Ordering::SeqCst) {
                                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
                            }
                            let bytes = if status == StatusCode::OK && data.len() > HTTP_PAGE_SIZE {
                                data[..HTTP_PAGE_SIZE].to_vec()
                            } else {
                                data.to_vec()
                            };
                            if let Some(exp) = expected_len {
                                if bytes.len() < exp {
                                    last_err = Some(io::Error::other(format!(
                                        "http range truncated: got {} of {} bytes",
                                        bytes.len(),
                                        exp
                                    )));
                                } else {
                                    return Ok(bytes);
                                }
                            } else {
                                return Ok(bytes);
                            }
                        }
                        Err(e) => {
                            last_err = Some(io::Error::other(format!("http range body failed: {e}")));
                        }
                    }
                } else {
                    let err = io::Error::other(format!("http range status {}", status.as_u16()));
                    if is_non_retryable_status(status) {
                        return Err(err);
                    }
                    last_err = Some(err);
                }
            }
            Err(e) => {
                last_err = Some(io::Error::other(format!("http range send failed: {e}")));
            }
        }

        if let Some(&backoff_ms) = RETRY_BACKOFF_MS.get(attempt) {
            if cancellable_backoff_sleep(backoff_ms, &cancelled).await {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
        }
    }

    Err(last_err.unwrap_or_else(|| io::Error::other("http range fetch exhausted retries")))
}

struct HttpRangeInner {
    url: String,
    user_agent: Option<String>,
    client: Client,
    rt_handle: tokio::runtime::Handle,
    cursor: u64,
    total_len: Option<u64>,
    seekable: bool,
    fallback_body: Option<Vec<u8>>,
    store: Arc<Mutex<SharedPageStore>>,
    prefetch_cv: Arc<Condvar>,
}

impl HttpRangeInner {
    fn page_bounds(&self, page_idx: u64) -> Option<(u64, u64)> {
        let start = page_idx.checked_mul(HTTP_PAGE_SIZE as u64)?;
        if let Some(total) = self.total_len {
            if start >= total {
                return None;
            }
            let end = (start + HTTP_PAGE_SIZE as u64 - 1).min(total.saturating_sub(1));
            Some((start, end))
        } else {
            Some((start, start + HTTP_PAGE_SIZE as u64 - 1))
        }
    }

    /// Spawns a non-blocking background prefetch of `next_page_idx` so sequential decoding never
    /// stalls waiting for YouTube HTTP Range round-trips.
    fn maybe_prefetch_next(&self, next_page_idx: u64, cancelled: &Arc<AtomicBool>) {
        if self.fallback_body.is_some() || cancelled.load(Ordering::SeqCst) {
            return;
        }
        let Some((start, end)) = self.page_bounds(next_page_idx) else {
            return;
        };
        {
            let mut guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
            if guard.cache.contains(next_page_idx) || guard.in_flight.is_some() {
                return;
            }
            guard.in_flight = Some(next_page_idx);
        }

        let client = self.client.clone();
        let url = self.url.clone();
        let ua = self.user_agent.clone();
        let store = Arc::clone(&self.store);
        let cv = Arc::clone(&self.prefetch_cv);
        let cancel = Arc::clone(cancelled);

        let expected_len = self
            .total_len
            .map(|_| (end - start + 1) as usize);
        self.rt_handle.spawn(async move {
            let res = fetch_range_page_async(
                client,
                url,
                ua,
                start,
                end,
                expected_len,
                Arc::clone(&cancel),
            )
            .await;
            {
                let mut guard = store.lock().unwrap_or_else(|e| e.into_inner());
                if let Ok(bytes) = res {
                    if !cancel.load(Ordering::SeqCst) {
                        guard.cache.insert(next_page_idx, bytes);
                    }
                }
                if guard.in_flight == Some(next_page_idx) {
                    guard.in_flight = None;
                }
            }
            cv.notify_all();
        });
    }

    fn fetch_page(&mut self, page_idx: u64, cancelled: &Arc<AtomicBool>) -> io::Result<()> {
        if cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }

        // If `page_idx` is already being prefetched in the background, await it up to a bounded
        // deadline instead of issuing a duplicate HTTP range request or hanging indefinitely.
        {
            let wait_started = std::time::Instant::now();
            let mut guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
            while guard.in_flight == Some(page_idx) {
                if cancelled.load(Ordering::SeqCst) {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
                }
                if wait_started.elapsed() >= PREFETCH_WAIT_DEADLINE {
                    guard.in_flight = None;
                    break;
                }
                let (next_guard, _) = self
                    .prefetch_cv
                    .wait_timeout(guard, Duration::from_millis(40))
                    .unwrap_or_else(|e| e.into_inner());
                guard = next_guard;
            }
            if guard.cache.contains(page_idx) {
                return Ok(());
            }
        }

        let Some((start, end)) = self.page_bounds(page_idx) else {
            return Ok(());
        };
        let expected_len = self.total_len.map(|_| (end - start + 1) as usize);
        let bytes = self.rt_handle.block_on(fetch_range_page_async(
            self.client.clone(),
            self.url.clone(),
            self.user_agent.clone(),
            start,
            end,
            expected_len,
            Arc::clone(cancelled),
        ))?;

        let mut guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
        guard.cache.insert(page_idx, bytes);
        Ok(())
    }
}

fn shared_audio_http_client() -> Result<Client, String> {
    static AUDIO_CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    let res = AUDIO_CLIENT.get_or_init(|| {
        Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .read_timeout(Duration::from_secs(7))
            .timeout(Duration::from_secs(12))
            .tcp_keepalive(Duration::from_secs(15))
            .pool_idle_timeout(Duration::from_secs(8))
            .pool_max_idle_per_host(2)
            .build()
            .map_err(|e| format!("http client init failed: {e}"))
    });
    res.clone()
}

/// Seekable HTTP range `MediaSource` with a bounded `1 MiB` (`256 KiB x 4`) LRU page cache,
/// asynchronous next-page prefetch, and 3-attempt automatic retry with backoff.
pub struct HttpRangeMediaSource {
    inner: Mutex<HttpRangeInner>,
    cancelled: Arc<AtomicBool>,
}

impl HttpRangeMediaSource {
    /// Opens an HTTPS audio stream (probing byte range `0..262143` with automatic retries).
    pub fn open(
        url: &str,
        user_agent: Option<String>,
        rt_handle: tokio::runtime::Handle,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        Self::open_internal(url, user_agent, rt_handle, cancelled, false)
    }

    #[cfg(test)]
    pub(crate) fn open_for_test(
        url: &str,
        user_agent: Option<String>,
        rt_handle: tokio::runtime::Handle,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        Self::open_internal(url, user_agent, rt_handle, cancelled, true)
    }

    fn open_internal(
        url: &str,
        user_agent: Option<String>,
        rt_handle: tokio::runtime::Handle,
        cancelled: Arc<AtomicBool>,
        allow_test_loopback: bool,
    ) -> Result<Self, String> {
        validate_stream_scheme(url, allow_test_loopback)?;
        if cancelled.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        let client = shared_audio_http_client()?;

        let probe_url = url.to_owned();
        let probe_ua = user_agent.clone();
        let probe_client = client.clone();
        let probe_cancel = Arc::clone(&cancelled);
        let range_hdr = format!("bytes=0-{}", HTTP_PAGE_SIZE - 1);

        let (status, total_len, first_chunk) = rt_handle.block_on(async move {
            let mut last_err = String::from("http open failed");
            for attempt in 0..=HTTP_MAX_RETRIES {
                if probe_cancel.load(Ordering::SeqCst) {
                    return Err("cancelled".to_owned());
                }
                let mut req = probe_client.get(&probe_url).header(RANGE, range_hdr.as_str());
                if let Some(ref agent) = probe_ua {
                    if !agent.trim().is_empty() {
                        req = req.header(USER_AGENT, agent.as_str());
                    }
                }
                match await_or_cancelled(req.send(), &probe_cancel)
                    .await
                    .map_err(|_| "cancelled".to_owned())?
                {
                    Ok(resp) => {
                        let status = resp.status();
                        if status == StatusCode::PARTIAL_CONTENT || status == StatusCode::OK {
                            let total = resp
                                .headers()
                                .get(CONTENT_RANGE)
                                .and_then(|v| v.to_str().ok())
                                .and_then(parse_content_range_total)
                                .or_else(|| {
                                    resp.headers()
                                        .get(CONTENT_LENGTH)
                                        .and_then(|v| v.to_str().ok())
                                        .and_then(|s| s.parse::<u64>().ok())
                                });
                            match await_or_cancelled(resp.bytes(), &probe_cancel)
                                .await
                                .map_err(|_| "cancelled".to_owned())?
                            {
                                Ok(data) => return Ok((status, total, data.to_vec())),
                                Err(e) => last_err = format!("http initial read failed: {e}"),
                            }
                        } else {
                            last_err = format!("http status {}", status.as_u16());
                            if is_non_retryable_status(status) {
                                return Err(last_err);
                            }
                        }
                    }
                    Err(e) => last_err = format!("http open failed: {e}"),
                }

                if let Some(&backoff_ms) = RETRY_BACKOFF_MS.get(attempt) {
                    if cancellable_backoff_sleep(backoff_ms, &probe_cancel).await {
                        return Err("cancelled".to_owned());
                    }
                }
            }
            Err(last_err)
        })?;

        let mut cache = PageLru::new(HTTP_MAX_CACHED_PAGES);
        let (seekable, resolved_len, fallback_body) = if status == StatusCode::PARTIAL_CONTENT {
            let len = total_len.or(Some(first_chunk.len() as u64));
            cache.insert(0, first_chunk);
            (true, len, None)
        } else {
            let len = Some(first_chunk.len() as u64);
            (true, len, Some(first_chunk))
        };

        let store = Arc::new(Mutex::new(SharedPageStore {
            cache,
            in_flight: None,
        }));
        let inner = HttpRangeInner {
            url: url.to_owned(),
            user_agent,
            client,
            rt_handle,
            cursor: 0,
            total_len: resolved_len,
            seekable,
            fallback_body,
            store,
            prefetch_cv: Arc::new(Condvar::new()),
        };

        // Immediately start prefetching page 1 in the background when streaming multi-page tracks.
        if inner.fallback_body.is_none() {
            inner.maybe_prefetch_next(1, &cancelled);
        }

        Ok(Self {
            inner: Mutex::new(inner),
            cancelled,
        })
    }

    #[cfg(test)]
    pub(crate) fn cached_bytes(&self) -> usize {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let store = inner.store.lock().unwrap_or_else(|e| e.into_inner());
        store.cache.cached_bytes()
    }
}

impl Read for HttpRangeMediaSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        if buf.is_empty() {
            return Ok(0);
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref body) = inner.fallback_body {
            let pos = usize::try_from(inner.cursor).unwrap_or(body.len());
            if pos >= body.len() {
                return Ok(0);
            }
            let n = (body.len() - pos).min(buf.len());
            buf[..n].copy_from_slice(&body[pos..pos + n]);
            inner.cursor += n as u64;
            return Ok(n);
        }
        if let Some(total) = inner.total_len {
            if inner.cursor >= total {
                return Ok(0);
            }
        }
        let page_idx = inner.cursor / HTTP_PAGE_SIZE as u64;
        let page_off = (inner.cursor % HTTP_PAGE_SIZE as u64) as usize;
        let cached = {
            let mut store = inner.store.lock().unwrap_or_else(|e| e.into_inner());
            store.cache.get(page_idx)
        };
        let page = match cached {
            Some(p) => p,
            None => {
                inner.fetch_page(page_idx, &self.cancelled)?;
                let mut store = inner.store.lock().unwrap_or_else(|e| e.into_inner());
                let Some(p) = store.cache.get(page_idx) else {
                    return Ok(0);
                };
                p
            }
        };

        // Keep the next sequential page warm asynchronously without blocking the decoder.
        inner.maybe_prefetch_next(page_idx + 1, &self.cancelled);

        if page_off >= page.len() {
            return Ok(0);
        }
        let n = (page.len() - page_off).min(buf.len());
        buf[..n].copy_from_slice(&page[page_off..page_off + n]);
        inner.cursor += n as u64;
        Ok(n)
    }
}

impl Seek for HttpRangeMediaSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let target: i128 = match pos {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::Current(d) => i128::from(inner.cursor) + i128::from(d),
            SeekFrom::End(d) => {
                let len = inner.total_len.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::Unsupported, "unknown stream length")
                })?;
                i128::from(len) + i128::from(d)
            }
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "negative seek position",
            ));
        }
        let target_u64 = u64::try_from(target)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "seek overflow"))?;
        inner.cursor = match inner.total_len {
            Some(total) => target_u64.min(total),
            None => target_u64,
        };
        Ok(inner.cursor)
    }
}

impl MediaSource for HttpRangeMediaSource {
    fn is_seekable(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .seekable
    }

    fn byte_len(&self) -> Option<u64> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .total_len
    }
}
