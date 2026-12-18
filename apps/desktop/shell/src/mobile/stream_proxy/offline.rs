//! RAM-only `.seao` v2 AEAD decryption handlers for offline covers and seekable `HTTP 206`
//! audio ranges served by the loopback proxy.
//!
//! Authenticates both the 80-byte container header and the first requested 64 KiB AEAD chunk
//! before emitting HTTP 200/206 response headers.

use std::{
    io::SeekFrom,
    sync::{Arc, Mutex},
};

use tokio::{
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    net::TcpStream,
};

use crate::offline::{self, OfflineSource, SEAO_HEADER_LEN, SEAO_TAG_LEN};

use super::http::{cors_header_block, write_empty_response, ParsedRequest};
use super::Inner;

pub(super) async fn serve_offline_cover(
    socket: &mut TcpStream,
    req: &ParsedRequest,
    state: &Arc<Mutex<Inner>>,
) -> Result<(), std::io::Error> {
    let cors = cors_header_block(req.origin.as_deref());
    if req.key.is_empty() || req.key.len() > 64 || !req.key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return write_empty_response(socket, "400 Bad Request", &cors, "").await;
    }
    let (covers_dir, auth) = {
        let guard = state.lock().unwrap_or_else(|e| e.into_inner());
        (guard.covers_dir.clone(), guard.auth.clone())
    };
    let (Some(dir), Some(auth)) = (covers_dir, auth) else {
        return write_empty_response(socket, "404 Not Found", &cors, "").await;
    };
    let Some(account_key) = auth.offline_key() else {
        return write_empty_response(socket, "403 Forbidden", &cors, "").await;
    };
    let path = dir.join(format!("{}.seao", req.key));
    let decrypted = tokio::task::spawn_blocking(move || offline::read_encrypted_blob(&path, &account_key))
        .await
        .ok()
        .and_then(Result::ok);
    let Some((bytes, mime)) = decrypted else {
        return write_empty_response(socket, "404 Not Found", &cors, "").await;
    };

    let head = format!(
        "HTTP/1.1 200 OK\r\n{cors}Cache-Control: private, max-age=31536000, immutable\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        mime,
        bytes.len()
    );
    socket.write_all(head.as_bytes()).await?;
    if req.method != "HEAD" {
        socket.write_all(&bytes).await?;
    }
    Ok(())
}

pub(super) async fn serve_offline_stream(
    socket: &mut TcpStream,
    req: &ParsedRequest,
    source: &OfflineSource,
) -> Result<(), std::io::Error> {
    let cors = cors_header_block(req.origin.as_deref());
    let Ok(mut file) = tokio::fs::File::open(&source.path).await else {
        return write_empty_response(socket, "404 Not Found", &cors, "").await;
    };

    // Re-read the authenticated metadata: the same track can be downloaded again
    // with a new salt after its old proxy URL was registered.
    let mut raw_header = [0u8; SEAO_HEADER_LEN as usize];
    let container = if file.read_exact(&mut raw_header).await.is_ok() {
        offline::decode_header(&raw_header, &source.account_key).ok()
    } else {
        None
    };
    let Some(container) = container else {
        return write_empty_response(socket, "403 Forbidden", &cors, "").await;
    };
    let total = container.payload_len;
    let expected_len = offline::expected_container_len(total, container.chunk_size);
    if expected_len != Some(file.metadata().await?.len()) {
        return write_empty_response(socket, "500 Internal Server Error", &cors, "").await;
    }
    // Range only applies to GET; HEAD describes the complete representation.
    let range = if req.method == "HEAD" { None } else { req.range.as_deref() };
    let range_parsed = match offline::parse_byte_range(range, total) {
        Ok(r) => r,
        Err(()) => {
            return write_empty_response(
                socket,
                "416 Range Not Satisfiable",
                &cors,
                &format!("Content-Range: bytes */{total}\r\n"),
            )
            .await;
        }
    };

    let (status_line, start, end, content_range_header) = match range_parsed {
        Some((s, e)) => (
            "HTTP/1.1 206 Partial Content",
            s,
            e,
            format!("Content-Range: bytes {s}-{e}/{total}\r\n"),
        ),
        None => ("HTTP/1.1 200 OK", 0, total.saturating_sub(1), String::new()),
    };

    let content_len = if total == 0 { 0 } else { end - start + 1 };
    if req.method == "HEAD" || content_len == 0 {
        let head = format!(
            "{status_line}\r\n{cors}Access-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges, Content-Type\r\nAccept-Ranges: bytes\r\nContent-Type: {}\r\nContent-Length: {content_len}\r\n{content_range_header}Connection: close\r\n\r\n",
            container.mime_type
        );
        socket.write_all(head.as_bytes()).await?;
        return Ok(());
    }

    let cs = u64::from(container.chunk_size);
    let first_chunk = start / cs;
    let last_chunk = end / cs;
    let Some(seek_offset) = offline::chunk_disk_offset(container.chunk_size, first_chunk) else {
        return write_empty_response(socket, "500 Internal Server Error", &cors, "").await;
    };
    if file.seek(SeekFrom::Start(seek_offset)).await.is_err() {
        return write_empty_response(socket, "500 Internal Server Error", &cors, "").await;
    }

    let keys = offline::derive_file_keys(&source.account_key, &container.salt);
    let mut ct_buf = Vec::new();

    // Authenticate the first requested chunk BEFORE sending HTTP 200/206 headers.
    let Some(first_plain_len) = offline::chunk_plain_len(total, container.chunk_size, first_chunk) else {
        return write_empty_response(socket, "500 Internal Server Error", &cors, "").await;
    };
    ct_buf.resize(first_plain_len + SEAO_TAG_LEN as usize, 0);
    if file.read_exact(&mut ct_buf).await.is_err() {
        return write_empty_response(socket, "500 Internal Server Error", &cors, "").await;
    }
    let Ok(first_plain) = offline::decrypt_chunk(&keys, &container, first_chunk, &ct_buf) else {
        return write_empty_response(socket, "403 Forbidden", &cors, "").await;
    };

    let head = format!(
        "{status_line}\r\n{cors}Access-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges, Content-Type\r\nAccept-Ranges: bytes\r\nContent-Type: {}\r\nContent-Length: {content_len}\r\n{content_range_header}Connection: close\r\n\r\n",
        container.mime_type
    );
    socket.write_all(head.as_bytes()).await?;

    let first_start = (start - first_chunk * cs) as usize;
    let first_end = if first_chunk == last_chunk {
        ((end - first_chunk * cs) as usize + 1).min(first_plain.len())
    } else {
        first_plain.len()
    };
    if socket.write_all(&first_plain[first_start..first_end]).await.is_err() {
        return Ok(());
    }

    for chunk_idx in (first_chunk + 1)..=last_chunk {
        let Some(plain_len) = offline::chunk_plain_len(total, container.chunk_size, chunk_idx) else {
            break;
        };
        ct_buf.resize(plain_len + SEAO_TAG_LEN as usize, 0);
        if file.read_exact(&mut ct_buf).await.is_err() {
            break;
        }
        let Ok(plain) = offline::decrypt_chunk(&keys, &container, chunk_idx, &ct_buf) else {
            break;
        };
        let slice_end = if chunk_idx == last_chunk {
            ((end - chunk_idx * cs) as usize + 1).min(plain.len())
        } else {
            plain.len()
        };
        if socket.write_all(&plain[..slice_end]).await.is_err() {
            break;
        }
    }

    Ok(())
}
