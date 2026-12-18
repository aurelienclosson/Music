//! Loopback integration tests for upstream `HTTP 206` streaming, truncated-body resume,
//! UA-dependent `Origin`/`Referer` headers, and immediate permit release on disconnect.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use reqwest::Client;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::Semaphore,
};

use super::server::{handle_connection, MAX_UPSTREAM_RESUMES};
use super::tests::{loopback_pair, proxy_state, split_response};
use super::{admit_connection, ProxyTarget, HEADER_TIMEOUT};

#[tokio::test(flavor = "current_thread")]
async fn authenticated_range_stream_keeps_its_quota_until_the_body_finishes() {
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_address = upstream.local_addr().unwrap();
    let (finish_body, release_body) = tokio::sync::oneshot::channel::<()>();
    let upstream_task = tokio::spawn(async move {
        let (mut socket, _) = upstream.accept().await.unwrap();
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while !request.ends_with(b"\r\n\r\n") {
            socket.read_exact(&mut byte).await.unwrap();
            request.push(byte[0]);
            assert!(request.len() <= 8192);
        }
        assert!(String::from_utf8_lossy(&request).to_ascii_lowercase().contains("range: bytes=1-4\r\n"));
        socket.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: 4\r\nContent-Range: bytes 1-4/5\r\nConnection: close\r\n\r\n").await.unwrap();
        release_body.await.unwrap();
        socket.write_all(b"data").await.unwrap();
    });

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let state = proxy_state();
    state.lock().unwrap().targets.insert("track".into(), ProxyTarget::Remote {
        url: format!("http://{upstream_address}/media"), user_agent: None,
    });
    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    // Do not inherit HTTP proxy environment variables: this fixture is loopback-only.
    let client = Client::builder().no_proxy().build().unwrap();
    let server = tokio::spawn(handle_connection(connection, client, "token", state));
    browser.write_all(b"GET /stream/token/track HTTP/1.1\r\nHost: localhost\r\nRange: bytes=1-4\r\n\r\n").await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(2), async {
        let mut byte = [0u8; 1];
        while !response.ends_with(b"\r\n\r\n") {
            browser.read_exact(&mut byte).await.unwrap();
            response.push(byte[0]);
        }
    }).await.unwrap();
    assert_eq!(slots.available_permits(), 0);
    finish_body.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), browser.read_to_end(&mut response)).await.unwrap().unwrap();
    server.await.unwrap().unwrap();
    upstream_task.await.unwrap();
    assert_eq!(slots.available_permits(), 1);
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 206 Partial Content"));
    assert!(head.contains("Content-Range: bytes 1-4/5\r\n"));
    assert_eq!(body, b"data");
}

#[tokio::test(flavor = "current_thread")]
async fn resumes_truncated_upstream_stream_via_range_without_dropping_body() {
    let payload: Vec<u8> = (0..65536).map(|i| (i % 251) as u8).collect();
    let expected_payload = payload.clone();
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_address = upstream.local_addr().unwrap();

    let upstream_task = tokio::spawn(async move {
        let total = payload.len();
        for attempt in 0..3 {
            let (mut socket, _) = upstream.accept().await.unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                socket.read_exact(&mut byte).await.unwrap();
                request.push(byte[0]);
            }
            let req_str = String::from_utf8_lossy(&request).to_ascii_lowercase();
            if attempt == 0 {
                // Initial ~5s burst followed by abrupt mid-stream TCP reset before Content-Length.
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(&payload[..16384]).await.unwrap();
                socket.shutdown().await.unwrap();
            } else if attempt == 1 {
                assert!(req_str.contains("range: bytes=16384-65535\r\n"), "unexpected resume range: {req_str}");
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nContent-Range: bytes 16384-65535/{total}\r\nConnection: close\r\n\r\n",
                    total - 16384
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(&payload[16384..32768]).await.unwrap();
                socket.shutdown().await.unwrap();
            } else {
                assert!(req_str.contains("range: bytes=32768-65535\r\n"), "unexpected second resume range: {req_str}");
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nContent-Range: bytes 32768-65535/{total}\r\nConnection: close\r\n\r\n",
                    total - 32768
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(&payload[32768..]).await.unwrap();
            }
        }
    });

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let state = proxy_state();
    state.lock().unwrap().targets.insert("track".into(), ProxyTarget::Remote {
        url: format!("http://{upstream_address}/media"),
        user_agent: Some("com.google.android.apps.youtube.vr.oculus/1.60.19".into()),
    });
    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    let client = Client::builder().no_proxy().build().unwrap();
    let server = tokio::spawn(handle_connection(connection, client, "token", state));

    browser.write_all(b"GET /stream/token/track HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), browser.read_to_end(&mut response)).await.unwrap().unwrap();
    server.await.unwrap().unwrap();
    upstream_task.await.unwrap();
    assert_eq!(slots.available_permits(), 1);
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 200 OK"));
    assert!(head.contains("Content-Length: 65536\r\n"));
    assert_eq!(body.len(), expected_payload.len());
    assert_eq!(body, expected_payload.as_slice());
}

#[tokio::test(flavor = "current_thread")]
async fn omits_web_origin_for_mobile_ua_and_surfaces_upstream_403_cleanly() {
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_address = upstream.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::<String>::new()));
    let captured_srv = captured.clone();

    let upstream_task = tokio::spawn(async move {
        for idx in 0..2 {
            let (mut socket, _) = upstream.accept().await.unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                socket.read_exact(&mut byte).await.unwrap();
                request.push(byte[0]);
            }
            captured_srv.lock().unwrap().push(String::from_utf8_lossy(&request).into_owned());
            if idx == 0 {
                socket.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
            } else {
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/webm\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").await.unwrap();
            }
        }
    });

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let state = proxy_state();
    let client = Client::builder().no_proxy().build().unwrap();

    // 1. Mobile ANDROID_VR UA: must omit Origin/Referer and forward 403 Upstream cleanly.
    state.lock().unwrap().targets.insert("mobile".into(), ProxyTarget::Remote {
        url: format!("http://{upstream_address}/vr"),
        user_agent: Some("com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; Android 12)".into()),
    });
    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    let server = tokio::spawn(handle_connection(connection, client.clone(), "token", state.clone()));
    browser.write_all(b"GET /stream/token/mobile HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
    let mut resp = Vec::new();
    browser.read_to_end(&mut resp).await.unwrap();
    server.await.unwrap().unwrap();
    let (head, body) = split_response(&resp);
    assert!(head.starts_with("HTTP/1.1 403 Upstream"));
    assert!(body.is_empty());

    // 2. Web Mozilla UA: must include music.youtube.com Origin & Referer.
    state.lock().unwrap().targets.insert("web".into(), ProxyTarget::Remote {
        url: format!("http://{upstream_address}/web"),
        user_agent: None,
    });
    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    let server = tokio::spawn(handle_connection(connection, client, "token", state));
    browser.write_all(b"GET /stream/token/web HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
    let mut resp = Vec::new();
    browser.read_to_end(&mut resp).await.unwrap();
    server.await.unwrap().unwrap();
    let (head, body) = split_response(&resp);
    assert!(head.starts_with("HTTP/1.1 200 OK"));
    assert_eq!(body, b"ok");

    upstream_task.await.unwrap();
    let reqs = captured.lock().unwrap();
    let mobile_req = reqs[0].to_ascii_lowercase();
    assert!(!mobile_req.contains("\norigin:"), "mobile UA must omit Origin: {mobile_req}");
    assert!(!mobile_req.contains("\nreferer:"), "mobile UA must omit Referer: {mobile_req}");
    assert!(mobile_req.contains("user-agent: com.google.android.apps.youtube.vr.oculus/1.60.19"));

    let web_req = reqs[1].to_ascii_lowercase();
    assert!(web_req.contains("origin: https://music.youtube.com\r\n"));
    assert!(web_req.contains("referer: https://music.youtube.com/\r\n"));
}

#[tokio::test(flavor = "current_thread")]
async fn client_disconnect_releases_connection_permit_immediately() {
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_address = upstream.local_addr().unwrap();
    let (connected_tx, connected_rx) = tokio::sync::oneshot::channel::<()>();
    let (_release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();

    let _upstream_task = tokio::spawn(async move {
        let (_socket, _) = upstream.accept().await.unwrap();
        let _ = connected_tx.send(());
        // Hold upstream socket open indefinitely without replying.
        let _ = release_rx.await;
    });

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let state = proxy_state();
    state.lock().unwrap().targets.insert("stall".into(), ProxyTarget::Remote {
        url: format!("http://{upstream_address}/stall"),
        user_agent: None,
    });
    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    assert_eq!(slots.available_permits(), 0);
    let client = Client::builder().no_proxy().build().unwrap();
    let server = tokio::spawn(handle_connection(connection, client, "token", state));

    browser.write_all(b"GET /stream/token/stall HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), connected_rx).await.unwrap().unwrap();
    assert_eq!(slots.available_permits(), 0);

    // Drop the local <audio> socket while upstream is stalled: permit must be freed immediately.
    drop(browser);
    tokio::time::timeout(Duration::from_secs(1), server).await.unwrap().unwrap().unwrap();
    assert_eq!(slots.available_permits(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn rejects_206_resume_with_missing_or_malformed_content_range() {
    let payload: Vec<u8> = (0..32768).map(|i| (i % 251) as u8).collect();
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_address = upstream.local_addr().unwrap();

    let upstream_task = tokio::spawn(async move {
        let total = payload.len();
        // 1 initial truncated 200 + MAX_UPSTREAM_RESUMES (4) bad 206 resume replies
        for attempt in 0..=MAX_UPSTREAM_RESUMES {
            let (mut socket, _) = upstream.accept().await.unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                socket.read_exact(&mut byte).await.unwrap();
                request.push(byte[0]);
            }
            if attempt == 0 {
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(&payload[..8192]).await.unwrap();
                socket.shutdown().await.unwrap();
            } else if attempt % 2 == 1 {
                // 206 missing Content-Range header entirely
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    total - 8192
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(&payload[8192..]).await.unwrap();
            } else {
                // 206 with malformed Content-Range
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nContent-Range: bytes */{total}\r\nConnection: close\r\n\r\n",
                    total - 8192
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(&payload[8192..]).await.unwrap();
            }
        }
    });

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let slots = Arc::new(Semaphore::new(1));
    let state = proxy_state();
    state.lock().unwrap().targets.insert("bad206".into(), ProxyTarget::Remote {
        url: format!("http://{upstream_address}/media"),
        user_agent: None,
    });
    let (mut browser, socket) = loopback_pair(&listener).await;
    let connection = admit_connection(socket, &slots, HEADER_TIMEOUT).unwrap();
    let client = Client::builder().no_proxy().build().unwrap();
    let server = tokio::spawn(handle_connection(connection, client, "token", state));

    browser.write_all(b"GET /stream/token/bad206 HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), browser.read_to_end(&mut response)).await.unwrap().unwrap();
    server.await.unwrap().unwrap();
    upstream_task.await.unwrap();
    assert_eq!(slots.available_permits(), 1);
    let (head, body) = split_response(&response);
    assert!(head.starts_with("HTTP/1.1 200 OK"));
    assert!(head.contains("Content-Length: 32768\r\n"));
    // Must stop at the initial 8192 bytes rather than splicing unverified 206 payloads.
    assert_eq!(body.len(), 8192);
}
