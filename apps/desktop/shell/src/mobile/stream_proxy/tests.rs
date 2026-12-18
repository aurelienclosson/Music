//! Unit tests for loopback proxy HTTP parsing, `.seao` offline streaming, CORS/method guards,
//! and connection-quota admission deadlines.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use reqwest::Client;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
};

use crate::offline::{self, OfflineSource, SEAO_HEADER_LEN};

use super::http::{parse_http_request, ParsedRequest, RequestKind};
use super::offline::serve_offline_stream;
use super::server::handle_connection;
use super::{
    admit_connection, global_connection_slots, random_token, Inner, ProxyTarget, StreamProxy,
    HEADER_TIMEOUT, MAX_REGISTERED,
};

pub(super) fn proxy_state() -> Arc<Mutex<Inner>> {
    Arc::new(Mutex::new(Inner {
        targets: HashMap::new(),
        order: VecDeque::new(),
        covers_dir: None,
        auth: None,
    }))
}

pub(super) fn split_response(response: &[u8]) -> (&str, &[u8]) {
    let split = response.windows(4).position(|bytes| bytes == b"\r\n\r\n").unwrap() + 4;
    (std::str::from_utf8(&response[..split]).unwrap(), &response[split..])
}

pub(super) async fn loopback_pair(listener: &TcpListener) -> (TcpStream, TcpStream) {
    let browser = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
    let (socket, _) = listener.accept().await.unwrap();
    (browser, socket)
}

async fn assert_peer_closed(socket: &mut TcpStream) {
    let mut byte = [0u8; 1];
    match tokio::time::timeout(Duration::from_secs(2), socket.read(&mut byte)).await {
        Ok(Ok(0)) | Ok(Err(_)) => {}
        other => panic!("rejected or expired connection must close promptly: {other:?}"),
    }
}

#[test]
fn parses_get_with_range_header_and_query_params() {
    let raw = "GET /stream/secretToken123/dQw4w9WgXcQ?t=1 HTTP/1.1\r\nHost: 127.0.0.1:54321\r\nRange: bytes=65536-\r\n\r\n";
    let parsed = parse_http_request(raw).unwrap();
    assert_eq!(parsed.method, "GET");
    assert_eq!(parsed.kind, RequestKind::Stream);
    assert_eq!(parsed.token, "secretToken123");
    assert_eq!(parsed.key, "dQw4w9WgXcQ");
    assert_eq!(parsed.range.as_deref(), Some("bytes=65536-"));

    let cover_raw = "GET /cover/secretToken123/a1b2c3d4e5f6 HTTP/1.1\r\nHost: 127.0.0.1:54321\r\n\r\n";
    let cover_parsed = parse_http_request(cover_raw).unwrap();
    assert_eq!(cover_parsed.kind, RequestKind::Cover);
    assert_eq!(cover_parsed.key, "a1b2c3d4e5f6");
}

#[test]
fn rejects_malformed_or_non_stream_paths() {
    assert!(parse_http_request("GET /other/path HTTP/1.1\r\n\r\n").is_none());
    assert!(parse_http_request("GET /stream/onlytoken HTTP/1.1\r\n\r\n").is_none());
    assert!(parse_http_request("GET /stream//empty HTTP/1.1\r\n\r\n").is_none());
    assert!(parse_http_request("GET /stream/token/key\r\n\r\n").is_none());
    assert!(parse_http_request("GET /stream/token/key HTTP/1.1 extra\r\n\r\n").is_none());
    assert!(parse_http_request("GET /stream/token/key HTTP/1.1\r\nRange: bytes=0-").is_none());
    assert!(parse_http_request("GET /stream/token/key HTTP/1.1\r\nRange: bytes=0-\r\nRange: bytes=1-\r\n\r\n").is_none());
}

#[test]
fn refreshing_a_registered_track_preserves_it_during_eviction() {
    let proxy = StreamProxy { port: 1, token: "token".into(), inner: proxy_state() };
    for i in 0..MAX_REGISTERED {
        proxy.register(&i.to_string(), format!("https://example.test/{i}"), None);
    }
    proxy.register("0", "https://example.test/refreshed".into(), None);
    proxy.register("new", "https://example.test/new".into(), None);
    let guard = proxy.inner.lock().unwrap();
    assert_eq!(guard.targets.len(), MAX_REGISTERED);
    assert_eq!(guard.order.len(), MAX_REGISTERED);
    assert!(guard.targets.contains_key("0"));
    assert!(!guard.targets.contains_key("1"));
}

struct TestContainer(OfflineSource, PathBuf);

impl TestContainer {
    fn new(payload: &[u8]) -> Self {
        let account_key = [7u8; 32];
        let dir = std::env::temp_dir().join(format!("seaow-proxy-test-{}", random_token()));
        let path = dir.join("container.seao");
        offline::write_encrypted_blob(&path, &account_key, payload, "audio/mp4").unwrap();
        let raw = std::fs::read(&path).unwrap();
        let mut hdr_bytes = [0u8; SEAO_HEADER_LEN as usize];
        hdr_bytes.copy_from_slice(&raw[..SEAO_HEADER_LEN as usize]);
        let hdr = offline::decode_header(&hdr_bytes, &account_key).unwrap();
        Self(
            OfflineSource {
                path,
                account_key,
                salt: hdr.salt,
                payload_len: payload.len() as u64,
                chunk_size: hdr.chunk_size,
                mime_type: "audio/mp4".into(),
            },
            dir,
        )
    }
}

impl Drop for TestContainer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

async fn offline_response(source: &OfflineSource, method: &str, range: Option<&str>) -> Vec<u8> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let request = ParsedRequest {
        method: method.into(),
        kind: RequestKind::Stream,
        token: "token".into(),
        key: "track".into(),
        range: range.map(str::to_owned),
        origin: Some("http://tauri.localhost".into()),
    };
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        serve_offline_stream(&mut socket, &request, source).await.unwrap();
    };
    let browser = async {
        let mut socket = TcpStream::connect(address).await.unwrap();
        let mut response = Vec::new();
        socket.read_to_end(&mut response).await.unwrap();
        response
    };
    let ((), response) = tokio::join!(server, browser);
    response
}

#[tokio::test(flavor = "current_thread")]
async fn streams_replaced_container_using_its_current_salt_length_and_type() {
    let payload = b"downloaded again with a new salt";
    let mut container = TestContainer::new(payload);
    container.0.salt = [99; 32];
    container.0.payload_len = 2;
    container.0.mime_type = "audio/webm".into();
    let response = offline_response(&container.0, "GET", None).await;
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 200 OK"));
    assert!(head.contains("Access-Control-Allow-Origin: http://tauri.localhost\r\n"));
    assert!(head.contains("Content-Type: audio/mp4\r\n"));
    assert!(head.contains(&format!("Content-Length: {}\r\n", payload.len())));
    assert_eq!(body, payload);
}

#[tokio::test(flavor = "current_thread")]
async fn serves_decrypted_ranges_and_head_without_a_body() {
    let payload: Vec<u8> = (0..70000).map(|i| (i % 251) as u8).collect();
    let container = TestContainer::new(&payload);
    let response = offline_response(&container.0, "GET", Some("bytes=19-66000")).await;
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 206 Partial Content"));
    assert!(head.contains("Content-Range: bytes 19-66000/70000\r\n"));
    assert_eq!(body, &payload[19..=66000]);

    let response = offline_response(&container.0, "GET", Some("bytes=-10")).await;
    let (_, body) = split_response(&response);
    assert_eq!(body, &payload[payload.len() - 10..]);

    let response = offline_response(&container.0, "HEAD", Some("bytes=999999-")).await;
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 200 OK"));
    assert!(head.contains("Content-Length: 70000\r\n"));
    assert!(body.is_empty());

    let response = offline_response(&container.0, "GET", Some("bytes=70000-")).await;
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 416 Range Not Satisfiable"));
    assert!(head.contains("Content-Range: bytes */70000\r\n"));
    assert!(body.is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn refuses_truncated_and_tampered_containers_before_sending_success_headers() {
    let container = TestContainer::new(b"payload");
    std::fs::OpenOptions::new().write(true).open(&container.0.path).unwrap().set_len(SEAO_HEADER_LEN + 2).unwrap();
    let response = offline_response(&container.0, "GET", None).await;
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 500 Internal Server Error"));
    assert!(body.is_empty());

    let tampered = TestContainer::new(b"authenticated payload");
    let mut raw = std::fs::read(&tampered.0.path).unwrap();
    raw[SEAO_HEADER_LEN as usize] ^= 0xFF;
    std::fs::write(&tampered.0.path, &raw).unwrap();
    let response = offline_response(&tampered.0, "GET", None).await;
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 403 Forbidden"));
    assert!(body.is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn rejects_untrusted_cors_origins_and_disallowed_remote_targets() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let state = proxy_state();
    state.lock().unwrap().targets.insert("evil".into(), ProxyTarget::Remote {
        url: "https://169.254.169.254/latest/meta-data".into(),
        user_agent: None,
    });

    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    let serve = handle_connection(connection, Client::new(), "token", state.clone());
    let send = async {
        browser.write_all(b"GET /stream/token/evil HTTP/1.1\r\nHost: localhost\r\nOrigin: https://evil.example\r\n\r\n").await.unwrap();
        let mut out = Vec::new();
        browser.read_to_end(&mut out).await.unwrap();
        out
    };
    let (res, out) = tokio::join!(serve, send);
    res.unwrap();
    let (head, _) = split_response(&out);
    assert!(head.starts_with("HTTP/1.1 403 Forbidden"));
    assert!(!head.contains("Access-Control-Allow-Origin"));

    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    let serve = handle_connection(connection, Client::new(), "token", state);
    let send = async {
        browser.write_all(b"GET /stream/token/evil HTTP/1.1\r\nHost: localhost\r\nOrigin: http://tauri.localhost\r\n\r\n").await.unwrap();
        let mut out = Vec::new();
        browser.read_to_end(&mut out).await.unwrap();
        out
    };
    let (res, out) = tokio::join!(serve, send);
    res.unwrap();
    let (head, _) = split_response(&out);
    assert!(head.starts_with("HTTP/1.1 403 Forbidden"));
}

async fn proxy_response(method: &str, state: Arc<Mutex<Inner>>) -> Vec<u8> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let server = async {
        let (socket, _) = listener.accept().await.unwrap();
        let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
        handle_connection(connection, Client::new(), "token", state).await.unwrap();
    };
    let browser = async {
        let mut socket = TcpStream::connect(address).await.unwrap();
        socket.write_all(format!("{method} /stream/token/track HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes()).await.unwrap();
        let mut response = Vec::new();
        socket.read_to_end(&mut response).await.unwrap();
        response
    };
    let ((), response) = tokio::join!(server, browser);
    response
}

#[tokio::test(flavor = "current_thread")]
async fn refuses_unsupported_methods_and_offline_streams_without_an_active_account() {
    let state = proxy_state();
    let container = TestContainer::new(b"private media");
    state.lock().unwrap().targets.insert("track".into(), ProxyTarget::Offline(container.0.clone()));
    let response = proxy_response("POST", state.clone()).await;
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 405 Method Not Allowed"));
    assert!(body.is_empty());
    let response = proxy_response("GET", state).await;
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 403 Forbidden"));
    assert!(body.is_empty());
}

#[test]
fn connection_quota_is_shared_by_all_proxy_listeners() {
    assert!(Arc::ptr_eq(&global_connection_slots(), &global_connection_slots()));
}

#[tokio::test(flavor = "current_thread")]
async fn admission_rejects_excess_connections_without_waiting_and_returns_slots_on_drop() {
    // Two tiny loopback listeners exercise the same admission gate, without filling
    // the real process-wide quota or interfering with concurrently running tests.
    let first = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let second = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(2));
    let (_browser_a, socket_a) = loopback_pair(&first).await;
    let a = admit_connection(socket_a, &slots, HEADER_TIMEOUT).unwrap();
    let (_browser_b, socket_b) = loopback_pair(&second).await;
    let b = admit_connection(socket_b, &slots, HEADER_TIMEOUT).unwrap();
    assert_eq!(slots.available_permits(), 0);

    let (mut rejected, socket) = loopback_pair(&first).await;
    assert!(admit_connection(socket, &slots, HEADER_TIMEOUT).is_none());
    assert_peer_closed(&mut rejected).await;
    assert_eq!(slots.available_permits(), 0);

    drop(a);
    assert_eq!(slots.available_permits(), 1);
    let (_browser_c, socket_c) = loopback_pair(&second).await;
    let c = admit_connection(socket_c, &slots, HEADER_TIMEOUT).unwrap();
    assert_eq!(slots.available_permits(), 0);
    drop(b);
    drop(c);
    assert_eq!(slots.available_permits(), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn partial_header_bytes_do_not_extend_the_total_header_deadline() {
    let client = Client::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, Duration::from_millis(200)).unwrap();
    let server = tokio::spawn(handle_connection(connection, client, "token", proxy_state()));
    browser.write_all(b"GET ").await.unwrap();
    // Each fragment arrives well before the old per-read five-second timeout.
    // The fixed admission deadline must still close this incomplete request.
    for _ in 0..12 {
        tokio::time::sleep(Duration::from_millis(25)).await;
        if browser.write_all(b"x").await.is_err() { break; }
    }
    tokio::time::timeout(Duration::from_secs(2), server).await.unwrap().unwrap().unwrap();
    assert_eq!(slots.available_permits(), 1);
    assert_peer_closed(&mut browser).await;
}

#[tokio::test(flavor = "current_thread")]
async fn header_deadline_starts_at_admission_even_if_the_task_has_not_been_polled() {
    let client = Client::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, Duration::from_millis(20)).unwrap();
    browser.write_all(b"OPTIONS /stream/token/track HTTP/1.1\r\n\r\n").await.unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    handle_connection(connection, client, "token", proxy_state()).await.unwrap();
    assert_eq!(slots.available_permits(), 1);
    // Buffered bytes must not bypass an already expired deadline.
    assert_peer_closed(&mut browser).await;
}

#[tokio::test(flavor = "current_thread")]
async fn request_completion_errors_and_task_cancellation_release_the_connection_quota() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let client = Client::new();
    for (request, expected) in [
        ("OPTIONS /stream/token/track HTTP/1.1\r\n\r\n", "HTTP/1.1 204"),
        ("GET /stream/wrong/track HTTP/1.1\r\n\r\n", "HTTP/1.1 403"),
        ("GET /stream/token/missing HTTP/1.1\r\n\r\n", "HTTP/1.1 404"),
        ("malformed\r\n\r\n", "HTTP/1.1 400"),
        ("", ""),
    ] {
        let (mut browser, socket) = loopback_pair(&listener).await;
        let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
        assert_eq!(slots.available_permits(), 0);
        let serve = handle_connection(connection, client.clone(), "token", proxy_state());
        let receive = async {
            browser.write_all(request.as_bytes()).await.unwrap();
            browser.shutdown().await.unwrap();
            let mut response = Vec::new();
            browser.read_to_end(&mut response).await.unwrap();
            response
        };
        let (served, response) = tokio::time::timeout(Duration::from_secs(2), async { tokio::join!(serve, receive) }).await.unwrap();
        served.unwrap();
        assert!(String::from_utf8_lossy(&response).starts_with(expected));
        assert_eq!(slots.available_permits(), 1);
    }

    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    let task = tokio::spawn(handle_connection(connection, client, "token", proxy_state()));
    assert_eq!(slots.available_permits(), 0);
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert_eq!(slots.available_permits(), 1);
    assert_peer_closed(&mut browser).await;
}
