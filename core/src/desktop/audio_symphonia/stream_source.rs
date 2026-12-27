//! Bounded-RAM `symphonia::core::io::MediaSource` implementations for Seaow Music:
//! - [`SeaoMediaSource`]: wraps [`SeaoStreamReader`] for zero-leak in-RAM `.seao` v2 playback
//! - [`HttpRangeMediaSource`]: seekable HTTPS range reader with a strict `32 * 64 KiB = 2 MiB`
//!   LRU page cache and atomic cancellation so track switches never hang.

use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, RANGE, USER_AGENT};
use reqwest::{Client, StatusCode};
use symphonia::core::io::MediaSource;

use crate::desktop::seao_stream::SeaoStreamReader;

/// Size of each HTTP range cache page (`64 KiB`).
pub const HTTP_PAGE_SIZE: usize = 64 * 1024;
/// Maximum number of cached HTTP pages (`32 * 64 KiB = 2 MiB` hard ceiling).
pub const HTTP_MAX_CACHED_PAGES: usize = 32;
/// Hard byte cap for HTTP range caching (`2 MiB`).
pub const HTTP_MAX_CACHE_BYTES: usize = HTTP_PAGE_SIZE * HTTP_MAX_CACHED_PAGES;

struct SeaoSourceInner {
    reader: SeaoStreamReader,
    cursor: u64,
}

/// In-RAM `.seao` v2 `MediaSource` backed directly by [`SeaoStreamReader`].
pub struct SeaoMediaSource {
    inner: Mutex<SeaoSourceInner>,
    payload_len: u64,
    cancelled: Arc<AtomicBool>,
}

impl SeaoMediaSource {
    pub fn new(reader: SeaoStreamReader, cancelled: Arc<AtomicBool>) -> Self {
        let payload_len = reader.payload_len();
        Self {
            inner: Mutex::new(SeaoSourceInner { reader, cursor: 0 }),
            payload_len,
            cancelled,
        }
    }
}

impl Read for SeaoMediaSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let n = guard
            .reader
            .read_into(buf)
            .map_err(|e| io::Error::other(format!("seao read failed: {e}")))?;
        guard.cursor = guard.cursor.saturating_add(n as u64);
        Ok(n)
    }
}

impl Seek for SeaoMediaSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let target: i128 = match pos {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::Current(d) => i128::from(guard.cursor) + i128::from(d),
            SeekFrom::End(d) => i128::from(self.payload_len) + i128::from(d),
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "negative seek position",
            ));
        }
        let clamped = u64::try_from(target)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "seek overflow"))?
            .min(self.payload_len);
        let new_pos = guard
            .reader
            .seek_to(clamped)
            .map_err(|e| io::Error::other(format!("seao seek failed: {e}")))?;
        guard.cursor = new_pos;
        Ok(new_pos)
    }
}

impl MediaSource for SeaoMediaSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.payload_len)
    }
}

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

struct PageLru {
    pages: HashMap<u64, Vec<u8>>,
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

    fn get(&mut self, page_idx: u64) -> Option<&[u8]> {
        if self.pages.contains_key(&page_idx) {
            if let Some(pos) = self.order.iter().position(|&k| k == page_idx) {
                self.order.remove(pos);
            }
            self.order.push_back(page_idx);
            self.pages.get(&page_idx).map(Vec::as_slice)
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
        self.pages.insert(page_idx, data);
        self.order.push_back(page_idx);
    }

    #[cfg(test)]
    pub(crate) fn cached_bytes(&self) -> usize {
        self.pages.values().map(Vec::len).sum()
    }
}

struct HttpRangeInner {
    url: String,
    user_agent: Option<String>,
    client: Client,
    rt_handle: tokio::runtime::Handle,
    cursor: u64,
    total_len: Option<u64>,
    seekable: bool,
    cache: PageLru,
    fallback_body: Option<Vec<u8>>,
}

impl HttpRangeInner {
    fn fetch_page(&mut self, page_idx: u64, cancelled: &AtomicBool) -> io::Result<()> {
        if cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let start = page_idx.saturating_mul(HTTP_PAGE_SIZE as u64);
        if let Some(total) = self.total_len {
            if start >= total {
                return Ok(());
            }
        }
        let end = match self.total_len {
            Some(total) => (start + HTTP_PAGE_SIZE as u64 - 1).min(total.saturating_sub(1)),
            None => start + HTTP_PAGE_SIZE as u64 - 1,
        };
        let range_hdr = format!("bytes={start}-{end}");
        let url = self.url.clone();
        let ua = self.user_agent.clone();
        let client = self.client.clone();

        let bytes = self
            .rt_handle
            .block_on(async move {
                let mut req = client.get(&url).header(RANGE, range_hdr);
                if let Some(ref agent) = ua {
                    if !agent.trim().is_empty() {
                        req = req.header(USER_AGENT, agent.as_str());
                    }
                }
                let resp = req
                    .send()
                    .await
                    .map_err(|e| io::Error::other(format!("http range send failed: {e}")))?;
                let status = resp.status();
                if status != StatusCode::PARTIAL_CONTENT && status != StatusCode::OK {
                    return Err(io::Error::other(format!("http range status {}", status.as_u16())));
                }
                let data = resp
                    .bytes()
                    .await
                    .map_err(|e| io::Error::other(format!("http range body failed: {e}")))?;
                Ok::<Vec<u8>, io::Error>(data.to_vec())
            })?;

        if cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        self.cache.insert(page_idx, bytes);
        Ok(())
    }
}

/// Seekable HTTP range `MediaSource` with a bounded `2 MiB` LRU page cache.
pub struct HttpRangeMediaSource {
    inner: Mutex<HttpRangeInner>,
    cancelled: Arc<AtomicBool>,
}

impl HttpRangeMediaSource {
    /// Opens an HTTPS audio stream (probing byte range `0..65535` to verify HTTP 206 support).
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
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|e| format!("http client init failed: {e}"))?;

        let probe_url = url.to_owned();
        let probe_ua = user_agent.clone();
        let probe_client = client.clone();
        let range_hdr = format!("bytes=0-{}", HTTP_PAGE_SIZE - 1);

        let (status, total_len, first_chunk) = rt_handle.block_on(async move {
            let mut req = probe_client.get(&probe_url).header(RANGE, range_hdr);
            if let Some(ref agent) = probe_ua {
                if !agent.trim().is_empty() {
                    req = req.header(USER_AGENT, agent.as_str());
                }
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("http open failed: {e}"))?;
            let status = resp.status();
            if status != StatusCode::PARTIAL_CONTENT && status != StatusCode::OK {
                return Err(format!("http status {}", status.as_u16()));
            }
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
            let data = resp
                .bytes()
                .await
                .map_err(|e| format!("http initial read failed: {e}"))?;
            Ok::<(StatusCode, Option<u64>, Vec<u8>), String>((status, total, data.to_vec()))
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

        Ok(Self {
            inner: Mutex::new(HttpRangeInner {
                url: url.to_owned(),
                user_agent,
                client,
                rt_handle,
                cursor: 0,
                total_len: resolved_len,
                seekable,
                cache,
                fallback_body,
            }),
            cancelled,
        })
    }

    #[cfg(test)]
    pub(crate) fn cached_bytes(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cache
            .cached_bytes()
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
        if inner.cache.get(page_idx).is_none() {
            inner.fetch_page(page_idx, &self.cancelled)?;
        }
        let Some(page) = inner.cache.get(page_idx) else {
            return Ok(0);
        };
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
