//! HTTP/1.1 request parsing, WebView CORS allowlists, range/header helpers, and upstream
//! request builders for the local loopback stream proxy.

use reqwest::{header, Client};
use tokio::{io::AsyncWriteExt, net::TcpStream};

use crate::offline;

const ORIGIN: &str = "https://music.youtube.com";

pub(super) fn allowed_cors_origin(origin: Option<&str>) -> Option<&'static str> {
    match origin?.trim() {
        "http://tauri.localhost" => Some("http://tauri.localhost"),
        "https://tauri.localhost" => Some("https://tauri.localhost"),
        "tauri://localhost" => Some("tauri://localhost"),
        #[cfg(debug_assertions)]
        "http://localhost:5173" => Some("http://localhost:5173"),
        #[cfg(debug_assertions)]
        "http://127.0.0.1:5173" => Some("http://127.0.0.1:5173"),
        _ => None,
    }
}

pub(super) fn cors_header_block(origin: Option<&str>) -> String {
    match allowed_cors_origin(origin) {
        Some(allowed) => format!("Access-Control-Allow-Origin: {allowed}\r\nVary: Origin\r\n"),
        None => "Vary: Origin\r\n".to_owned(),
    }
}

pub(super) fn sanitize_header_value(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 256
        || trimmed.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0 || b < 0x20 || b == 0x7f)
    {
        None
    } else {
        Some(trimmed)
    }
}

pub(super) fn is_allowed_remote_target(url: &str) -> bool {
    #[cfg(test)]
    if url.starts_with("http://127.0.0.1:") {
        return true;
    }
    offline::is_allowed_stream_url(url)
}

fn should_send_web_origin(user_agent: &str) -> bool {
    user_agent.trim_start().starts_with("Mozilla/")
}

pub(super) fn build_upstream_request(
    client: &Client,
    method: &str,
    url: &str,
    ua: &str,
    range: Option<&str>,
) -> reqwest::RequestBuilder {
    let mut builder = if method == "HEAD" {
        client.head(url)
    } else {
        client.get(url)
    };
    builder = builder
        .header(header::USER_AGENT, ua)
        .header(header::ACCEPT_ENCODING, "identity");
    if should_send_web_origin(ua) {
        builder = builder
            .header(header::ORIGIN, ORIGIN)
            .header(header::REFERER, format!("{ORIGIN}/"));
    }
    if let Some(r) = range {
        builder = builder.header(header::RANGE, r);
    }
    builder
}

pub(super) fn parse_range_bounds(range: Option<&str>) -> Option<(u64, Option<u64>)> {
    let spec = range?.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start_s, end_s) = spec.split_once('-')?;
    let start_s = start_s.trim();
    if start_s.is_empty() {
        return None;
    }
    let start = start_s.parse::<u64>().ok()?;
    let end_s = end_s.trim();
    let end = if end_s.is_empty() {
        None
    } else {
        let parsed = end_s.parse::<u64>().ok()?;
        if parsed < start {
            return None;
        }
        Some(parsed)
    };
    Some((start, end))
}

pub(super) fn parse_content_range(value: &str) -> Option<(u64, u64, Option<u64>)> {
    let spec = value.trim().strip_prefix("bytes ")?;
    let (range_part, total_part) = spec.split_once('/')?;
    let (start_s, end_s) = range_part.split_once('-')?;
    let start = start_s.trim().parse::<u64>().ok()?;
    let end = end_s.trim().parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    let total = if total_part.trim() == "*" {
        None
    } else {
        Some(total_part.trim().parse::<u64>().ok()?)
    };
    Some((start, end, total))
}

// Note: standard WebView/Chromium <audio> range clients keep the TCP connection open until
// close(fd) on abort/seek rather than half-closing with shutdown(Shutdown::Write). Detecting
// Ok(0) (FIN) via peek is required to abort stalled upstream fetches and free
// MAX_ACTIVE_CONNECTIONS permits immediately when the client disconnects before headers arrive.
pub(super) async fn wait_client_disconnected(socket: &TcpStream) {
    let mut buf = [0u8; 1];
    match socket.peek(&mut buf).await {
        Ok(0) | Err(_) => {}
        Ok(_) => std::future::pending::<()>().await,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RequestKind {
    Stream,
    Cover,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ParsedRequest {
    pub(super) method: String,
    pub(super) kind: RequestKind,
    pub(super) token: String,
    pub(super) key: String,
    pub(super) range: Option<String>,
    pub(super) origin: Option<String>,
}

/// Parses the minimal HTTP/1.1 request line, `Range`, and `Origin` headers from the raw header block.
pub(super) fn parse_http_request(raw: &str) -> Option<ParsedRequest> {
    if !raw.contains("\r\n\r\n") {
        return None;
    }
    let mut lines = raw.lines();
    let request_line = lines.next()?.trim();
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_ascii_uppercase();
    let raw_path = parts.next()?;
    if !matches!(parts.next()?, "HTTP/1.0" | "HTTP/1.1") || parts.next().is_some() {
        return None;
    }
    let path = raw_path.split('?').next().unwrap_or(raw_path);

    let (kind, rest) = if let Some(r) = path.strip_prefix("/stream/") {
        (RequestKind::Stream, r)
    } else {
        (RequestKind::Cover, path.strip_prefix("/cover/")?)
    };

    let (token, key) = rest.split_once('/')?;
    if token.is_empty() || key.is_empty() {
        return None;
    }

    let mut range = None;
    let mut origin = None;
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            let name = name.trim();
            if name.eq_ignore_ascii_case("range") {
                if range.is_some() {
                    return None;
                }
                let v = val.trim();
                if !v.is_empty() {
                    range = Some(v.to_owned());
                }
            } else if name.eq_ignore_ascii_case("origin") {
                let v = val.trim();
                if !v.is_empty() {
                    origin = Some(v.to_owned());
                }
            }
        }
    }

    Some(ParsedRequest {
        method,
        kind,
        token: token.to_owned(),
        key: key.to_owned(),
        range,
        origin,
    })
}

pub(super) async fn write_empty_response(
    socket: &mut TcpStream,
    status: &str,
    cors: &str,
    extra: &str,
) -> Result<(), std::io::Error> {
    let resp = format!("HTTP/1.1 {status}\r\n{cors}{extra}Content-Length: 0\r\nConnection: close\r\n\r\n");
    socket.write_all(resp.as_bytes()).await
}
