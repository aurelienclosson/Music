//! Accepted loopback connection handler: constant-time token verification, CORS enforcement,
//! offline/remote target dispatch, and bounded upstream `HTTP 206` range streaming with resume.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use reqwest::{header, Client, StatusCode};
use subtle::ConstantTimeEq;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::Instant,
};

use crate::ytm::USER_AGENT;

use super::http::{
    allowed_cors_origin, build_upstream_request, cors_header_block, is_allowed_remote_target,
    parse_content_range, parse_http_request, parse_range_bounds, sanitize_header_value,
    wait_client_disconnected, write_empty_response, RequestKind,
};
use super::offline::{serve_offline_cover, serve_offline_stream};
use super::{AdmittedConnection, Inner, ProxyTarget};

pub(super) const MAX_UPSTREAM_RESUMES: usize = 4;
const RESUME_BACKOFF_MS: [u64; MAX_UPSTREAM_RESUMES] = [100, 250, 500, 1000];

pub(super) async fn handle_connection(
    connection: AdmittedConnection,
    client: Client,
    expected_token: &str,
    state: Arc<Mutex<Inner>>,
) -> Result<(), std::io::Error> {
    // The owned permit survives all awaits, early returns, errors and cancellation.
    // In particular, do not release it after authentication while a media response is still active.
    let AdmittedConnection { mut socket, _permit, header_deadline } = connection;
    let mut buf = [0u8; 8192];
    let mut filled = 0;
    loop {
        if filled >= buf.len() {
            break;
        }
        if Instant::now() >= header_deadline {
            return Ok(());
        }
        let n = match tokio::time::timeout_at(header_deadline, socket.read(&mut buf[filled..])).await {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => return Ok(()),
            Ok(Ok(n)) => n,
        };
        filled += n;
        if buf[..filled].windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }

    let raw = String::from_utf8_lossy(&buf[..filled]);
    let Some(req) = parse_http_request(&raw) else {
        socket
            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    };

    let token_matches = bool::from(req.token.as_bytes().ct_eq(expected_token.as_bytes()));
    if !token_matches {
        socket
            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    }

    let cors = cors_header_block(req.origin.as_deref());
    if req.origin.is_some() && allowed_cors_origin(req.origin.as_deref()).is_none() {
        log::warn!("[stream-proxy] rejected unexpected origin");
        return write_empty_response(&mut socket, "403 Forbidden", &cors, "").await;
    }

    if req.method == "OPTIONS" {
        let resp = format!(
            "HTTP/1.1 204 No Content\r\n{cors}Access-Control-Allow-Private-Network: true\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range, Content-Type, Accept\r\nAccess-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges, Content-Type\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        socket.write_all(resp.as_bytes()).await?;
        return Ok(());
    }

    if req.method != "GET" && req.method != "HEAD" {
        return write_empty_response(&mut socket, "405 Method Not Allowed", &cors, "Allow: GET, HEAD, OPTIONS\r\n").await;
    }

    if req.kind == RequestKind::Cover {
        return serve_offline_cover(&mut socket, &req, &state).await;
    }

    let target = {
        let guard = state.lock().unwrap_or_else(|e| e.into_inner());
        guard.targets.get(&req.key).cloned()
    };

    let Some(target) = target else {
        return write_empty_response(&mut socket, "404 Not Found", &cors, "").await;
    };

    let (target_url, target_ua) = match target {
        ProxyTarget::Offline(source) => {
            let auth = state.lock().unwrap_or_else(|e| e.into_inner()).auth.clone();
            if auth.and_then(|auth| auth.offline_key()) != Some(source.account_key) {
                return write_empty_response(&mut socket, "403 Forbidden", &cors, "").await;
            }
            return serve_offline_stream(&mut socket, &req, &source).await;
        }
        ProxyTarget::Remote { url, user_agent } => (url, user_agent),
    };

    if !is_allowed_remote_target(&target_url) {
        return write_empty_response(&mut socket, "403 Forbidden", &cors, "").await;
    }

    let ua = target_ua.as_deref().unwrap_or(USER_AGENT);
    let initial_range = req.range.as_deref().filter(|_| req.method == "GET");
    let builder = build_upstream_request(&client, &req.method, &target_url, ua, initial_range);

    let upstream_res = tokio::select! {
        biased;
        _ = wait_client_disconnected(&socket) => return Ok(()),
        res = builder.send() => res,
    };
    let mut upstream = match upstream_res {
        Ok(resp) => resp,
        Err(err) => {
            log::warn!("[stream-proxy] upstream fetch failed (502): {}", err.without_url());
            return write_empty_response(&mut socket, "502 Bad Gateway", &cors, "").await;
        }
    };
    if !is_allowed_remote_target(upstream.url().as_str()) {
        return write_empty_response(&mut socket, "403 Forbidden", &cors, "").await;
    }

    let status = upstream.status();
    let status_line = match status {
        StatusCode::PARTIAL_CONTENT => "HTTP/1.1 206 Partial Content",
        StatusCode::OK => "HTTP/1.1 200 OK",
        StatusCode::RANGE_NOT_SATISFIABLE => "HTTP/1.1 416 Range Not Satisfiable",
        other => {
            log::warn!("[stream-proxy] upstream rejected request with HTTP {}", other.as_u16());
            let status_str = format!("{} Upstream", other.as_u16());
            return write_empty_response(&mut socket, &status_str, &cors, "").await;
        }
    };

    let content_type = upstream
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(sanitize_header_value)
        .unwrap_or("audio/webm");

    let mut response_head = format!(
        "{status_line}\r\n{cors}Access-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges, Content-Type\r\nAccept-Ranges: bytes\r\nContent-Type: {content_type}\r\nConnection: close\r\n"
    );

    let header_content_len = upstream
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(sanitize_header_value)
        .map(str::to_owned);
    if let Some(ref len) = header_content_len {
        response_head.push_str(&format!("Content-Length: {len}\r\n"));
    }
    let header_content_range = upstream
        .headers()
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(sanitize_header_value)
        .map(str::to_owned);
    if let Some(ref cr) = header_content_range {
        response_head.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    if let Some(encoding) = upstream
        .headers()
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .and_then(sanitize_header_value)
    {
        response_head.push_str(&format!("Content-Encoding: {encoding}\r\n"));
    }
    response_head.push_str("\r\n");

    socket.write_all(response_head.as_bytes()).await?;

    if req.method == "HEAD" {
        return Ok(());
    }

    let expected_len = header_content_len.as_deref().and_then(|s| s.parse::<u64>().ok());
    let parsed_cr = header_content_range.as_deref().and_then(parse_content_range);
    let parsed_req_range = parse_range_bounds(initial_range);
    let stream_start: Option<u64> = if status == StatusCode::OK {
        Some(0)
    } else if let Some((s, _, _)) = parsed_cr {
        Some(s)
    } else {
        parsed_req_range.map(|(s, _)| s)
    };
    let absolute_end: Option<u64> = if let Some((_, e, _)) = parsed_cr {
        Some(e)
    } else if let Some(start) = stream_start {
        parsed_req_range
            .and_then(|(_, e)| e)
            .or_else(|| expected_len.and_then(|len| len.checked_sub(1).and_then(|d| start.checked_add(d))))
    } else {
        None
    };

    let mut bytes_sent: u64 = 0;
    let mut resumes_used: usize = 0;

    loop {
        let next_chunk = tokio::select! {
            biased;
            _ = wait_client_disconnected(&socket) => return Ok(()),
            chunk = upstream.chunk() => chunk,
        };

        match next_chunk {
            Ok(Some(chunk)) => {
                if chunk.is_empty() {
                    continue;
                }
                let slice = if let Some(exp) = expected_len {
                    let remaining = exp.saturating_sub(bytes_sent);
                    if remaining == 0 {
                        break;
                    }
                    let take = usize::try_from(remaining).unwrap_or(usize::MAX).min(chunk.len());
                    &chunk[..take]
                } else {
                    &chunk[..]
                };
                if socket.write_all(slice).await.is_err() {
                    return Ok(());
                }
                bytes_sent = bytes_sent.saturating_add(slice.len() as u64);
                if expected_len.is_some_and(|exp| bytes_sent >= exp) {
                    break;
                }
            }
            Ok(None) | Err(_) => {
                let is_complete = match expected_len {
                    Some(exp) => bytes_sent >= exp,
                    None => next_chunk.is_ok(),
                };
                if is_complete {
                    break;
                }

                let Some(start) = stream_start else {
                    log::warn!("[stream-proxy] upstream truncated without known byte offset ({bytes_sent} bytes sent)");
                    break;
                };
                let Some(next_offset) = start.checked_add(bytes_sent) else {
                    break;
                };
                if resumes_used >= MAX_UPSTREAM_RESUMES {
                    log::warn!("[stream-proxy] upstream truncated after {bytes_sent} bytes (resume limit reached)");
                    break;
                }
                if let Some(end) = absolute_end {
                    if next_offset > end {
                        break;
                    }
                }

                let backoff = Duration::from_millis(RESUME_BACKOFF_MS[resumes_used]);
                resumes_used += 1;
                tokio::select! {
                    biased;
                    _ = wait_client_disconnected(&socket) => return Ok(()),
                    _ = tokio::time::sleep(backoff) => {}
                }

                let resume_range = match absolute_end {
                    Some(end) => format!("bytes={next_offset}-{end}"),
                    None => format!("bytes={next_offset}-"),
                };
                let resume_req = build_upstream_request(&client, "GET", &target_url, ua, Some(&resume_range));
                let resumed = tokio::select! {
                    biased;
                    _ = wait_client_disconnected(&socket) => return Ok(()),
                    res = resume_req.send() => res,
                };
                let Ok(resp) = resumed else {
                    continue;
                };
                if !is_allowed_remote_target(resp.url().as_str()) {
                    log::warn!("[stream-proxy] upstream resume redirect blocked");
                    break;
                }
                let r_status = resp.status();
                let valid_offset = if r_status == StatusCode::PARTIAL_CONTENT {
                    resp.headers()
                        .get(header::CONTENT_RANGE)
                        .and_then(|v| v.to_str().ok())
                        .and_then(parse_content_range)
                        .is_some_and(|(s, _, _)| s == next_offset)
                } else {
                    r_status == StatusCode::OK && next_offset == 0
                };
                if !valid_offset {
                    log::warn!("[stream-proxy] upstream resume rejected (HTTP {}, offset {next_offset})", r_status.as_u16());
                    if r_status == StatusCode::FORBIDDEN || r_status == StatusCode::RANGE_NOT_SATISFIABLE {
                        break;
                    }
                    continue;
                }
                upstream = resp;
            }
        }
    }

    Ok(())
}
