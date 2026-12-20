//! Real HTTPS/WebSocket transports for Seaow Connect (`api.seaow.com`) and end-to-end encrypted
//! Listen Together rooms (`wss://together.seaow.com`).
//!
//! Enforces these security and reliability invariants:
//! - Production [`ConnectClient`] pins strictly to `https://api.seaow.com` and
//!   `wss://api.seaow.com/v1/connect/ws` over rustls TLS 1.2+.
//! - [`TogetherTransport`] pins relay hosts via [`resolve_allowed_relay`] (strictly
//!   `wss://together.seaow.com` in production), seals/opens every binary frame via
//!   [`TogetherRoomSession`] (`AES-256-GCM` with room-bound AAD + monotonic `ReplayWindow`),
//!   and rejects oversized (`> 64 KiB`) or tampered frames without poisoning room sequence state.
//! - Both WebSocket sessions provide bounded `tokio::sync::mpsc` inbound/outbound channels,
//!   periodic heartbeats, clean shutdown, and capped exponential backoff reconnection (`1s..30s`).

use std::fmt;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use reqwest::{header, Client, RequestBuilder, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{
        client::IntoClientRequest,
        http::header::{HeaderValue, AUTHORIZATION, ORIGIN},
        Message,
    },
};

use super::protocol::{
    extract_pair_code, is_valid_connect_id, sanitize_device_name, ConnectClientFrame,
    ConnectProtocolError, ConnectServerFrame, DeviceDescriptor, DevicePlatform, CONNECT_API_ORIGIN,
    CONNECT_WS_URL,
};
use super::together_e2e::{
    is_valid_room_id, resolve_allowed_relay, TogetherCryptoError, TogetherEnvelope,
    TogetherMessage, TogetherMessagePayload, TogetherRoomSession, TOGETHER_MAX_FRAME_BYTES,
};

const CONNECT_USER_AGENT: &str = "SeaowMusic/1.1.0 (https://music.seaow.com)";
const CONNECT_ORIGIN_HEADER: &str = "https://music.seaow.com";
const TOGETHER_ORIGIN_HEADER: &str = "https://tauri.localhost";
const WS_CHANNEL_CAPACITY: usize = 64;
const WS_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
const INITIAL_BACKOFF_SECS: u64 = 1;
const MAX_BACKOFF_SECS: u64 = 30;

/// Errors returned by Seaow Connect REST / WebSocket and Listen Together transports.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConnectTransportError {
    #[error("invalid transport parameter: {0}")]
    InvalidInput(String),
    #[error("device token unauthorized or revoked")]
    Unauthorized,
    #[error("rate limited by server (retry after {retry_after_secs}s)")]
    RateLimited { retry_after_secs: u64 },
    #[error("server returned HTTP {status}: {error}")]
    HttpStatus { status: u16, error: String },
    #[error("network transport failure: {0}")]
    Network(String),
    #[error("malformed JSON payload: {0}")]
    Json(String),
    #[error(transparent)]
    Protocol(#[from] ConnectProtocolError),
    #[error(transparent)]
    Crypto(#[from] TogetherCryptoError),
}

/// Authenticated Seaow Connect device credentials issued by `/v1/connect/pair/{create,claim}`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectCredentials {
    pub group_id: String,
    pub device_id: String,
    pub device_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
}

impl fmt::Debug for ConnectCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectCredentials")
            .field("group_id", &self.group_id)
            .field("device_id", &self.device_id)
            .field("device_token", &"[REDACTED]")
            .field("device_name", &self.device_name)
            .finish()
    }
}

/// Response from `POST /v1/connect/pair/create`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairCreateResult {
    pub group_id: String,
    pub device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
    pub code: String,
    pub qr_uri: String,
    pub expires_at: u64,
    #[serde(default)]
    pub active_device_id: Option<String>,
    #[serde(default)]
    pub devices: Vec<DeviceDescriptor>,
    #[serde(default)]
    pub server_time: u64,
}

/// Response from `POST /v1/connect/pair/claim`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairClaimResult {
    pub group_id: String,
    pub device_id: String,
    pub device_token: String,
    #[serde(default)]
    pub active_device_id: Option<String>,
    #[serde(default)]
    pub devices: Vec<DeviceDescriptor>,
    #[serde(default)]
    pub server_time: u64,
}

impl PairClaimResult {
    pub fn to_credentials(&self, device_name: Option<String>) -> ConnectCredentials {
        ConnectCredentials {
            group_id: self.group_id.clone(),
            device_id: self.device_id.clone(),
            device_token: self.device_token.clone(),
            device_name,
        }
    }
}

/// Response from `GET /v1/connect/devices` and `DELETE /v1/connect/devices/<id>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectDevicesResponse {
    #[serde(default)]
    pub active_device_id: Option<String>,
    #[serde(default)]
    pub devices: Vec<DeviceDescriptor>,
    #[serde(default)]
    pub server_time: u64,
}

/// Inbound events emitted by a supervised Seaow Connect WebSocket session.
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectWsEvent {
    Connected,
    Frame(ConnectServerFrame),
    Disconnected { will_reconnect: bool, reason: String },
    AuthRejected { code: u16, reason: String },
}

/// Active Seaow Connect WebSocket handle exposing bounded outbound/inbound channels and shutdown.
pub struct ConnectWsHandle {
    pub outbound: mpsc::Sender<ConnectClientFrame>,
    pub inbound: mpsc::Receiver<ConnectWsEvent>,
    shutdown: watch::Sender<bool>,
}

impl ConnectWsHandle {
    pub async fn send(&self, frame: ConnectClientFrame) -> Result<(), ConnectTransportError> {
        self.outbound.send(frame).await.map_err(|_| ConnectTransportError::Network("connect websocket closed".into()))
    }
    pub async fn recv(&mut self) -> Option<ConnectWsEvent> { self.inbound.recv().await }
    pub fn split(self) -> (mpsc::Sender<ConnectClientFrame>, mpsc::Receiver<ConnectWsEvent>, watch::Sender<bool>) {
        (self.outbound, self.inbound, self.shutdown)
    }
    pub fn close(&self) { let _ = self.shutdown.send(true); }
}

/// Pure-Rust Seaow Connect REST and WebSocket transport client (`api.seaow.com`).
#[derive(Clone)]
pub struct ConnectClient {
    http: Client,
    api_origin: String,
    ws_url: String,
}

impl Default for ConnectClient {
    fn default() -> Self { Self::new() }
}

fn next_backoff(current_secs: u64) -> u64 {
    current_secs.saturating_mul(2).clamp(INITIAL_BACKOFF_SECS, MAX_BACKOFF_SECS)
}

async fn sleep_or_shutdown(secs: u64, shutdown_rx: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        _ = tokio::time::sleep(Duration::from_secs(secs)) => false,
        _ = shutdown_rx.changed() => true,
    }
}

fn validate_credentials(creds: &ConnectCredentials) -> Result<(), ConnectTransportError> {
    if !is_valid_connect_id(&creds.group_id) {
        return Err(ConnectProtocolError::InvalidIdentifier(creds.group_id.clone()).into());
    }
    if !is_valid_connect_id(&creds.device_id) {
        return Err(ConnectProtocolError::InvalidIdentifier(creds.device_id.clone()).into());
    }
    let tok = creds.device_token.trim();
    if tok.len() < 16 || tok.bytes().any(|b| b.is_ascii_control()) {
        return Err(ConnectTransportError::InvalidInput("malformed device_token".into()));
    }
    Ok(())
}

fn clean_devices(devices: Vec<DeviceDescriptor>) -> Vec<DeviceDescriptor> {
    devices.into_iter().filter_map(|d| d.sanitized().ok()).collect()
}

fn percent_encode_query(raw: &str) -> String {
    crate::resolver::formats::percent_encode(raw)
}

async fn send_json<T: DeserializeOwned>(req: RequestBuilder) -> Result<T, ConnectTransportError> {
    let resp = req
        .header(header::ORIGIN, CONNECT_ORIGIN_HEADER)
        .send()
        .await
        .map_err(|e| ConnectTransportError::Network(e.without_url().to_string()))?;
    let status = resp.status();
    if status == StatusCode::UNAUTHORIZED {
        return Err(ConnectTransportError::Unauthorized);
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        let retry_after_secs = resp
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(5);
        return Err(ConnectTransportError::RateLimited { retry_after_secs });
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let error = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| status.canonical_reason().unwrap_or("http_error").to_owned());
        return Err(ConnectTransportError::HttpStatus { status: status.as_u16(), error });
    }
    resp.json::<T>().await.map_err(|e| ConnectTransportError::Json(e.to_string()))
}

fn build_connect_ws_url(ws_base: &str, group_id: &str, device_id: &str) -> String {
    format!(
        "{}?groupId={}&deviceId={}",
        ws_base.trim_end_matches('/'),
        percent_encode_query(group_id),
        percent_encode_query(device_id)
    )
}

impl ConnectClient {
    /// Creates a production [`ConnectClient`] pinned strictly to `https://api.seaow.com` and
    /// `wss://api.seaow.com/v1/connect/ws` using rustls TLS 1.2+.
    pub fn new() -> Self {
        Self::with_endpoints(CONNECT_API_ORIGIN, CONNECT_WS_URL, false).unwrap_or_else(|_| Self {
            http: Client::new(),
            api_origin: CONNECT_API_ORIGIN.to_owned(),
            ws_url: CONNECT_WS_URL.to_owned(),
        })
    }

    /// Creates a [`ConnectClient`] with explicit endpoints (allows `http://127.0.0.1` /
    /// `ws://127.0.0.1` only when `allow_localhost` is `true` for local integration tests).
    pub fn with_endpoints(api_origin: &str, ws_url: &str, allow_localhost: bool) -> Result<Self, ConnectTransportError> {
        let origin_trim = api_origin.trim().trim_end_matches('/');
        let ws_trim = ws_url.trim().trim_end_matches('/');
        let https_ok = origin_trim.starts_with("https://") && ws_trim.starts_with("wss://");
        let local_ok = allow_localhost
            && (origin_trim.starts_with("http://127.0.0.1:") || origin_trim.starts_with("http://localhost:"))
            && (ws_trim.starts_with("ws://127.0.0.1:") || ws_trim.starts_with("ws://localhost:"));
        if !https_ok && !local_ok {
            return Err(ConnectTransportError::InvalidInput("Connect endpoints must use https:// and wss://".into()));
        }
        let mut builder = Client::builder()
            .user_agent(CONNECT_USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .tcp_nodelay(true);
        if https_ok {
            builder = builder.https_only(true).min_tls_version(reqwest::tls::Version::TLS_1_2);
        }
        let http = builder.build().map_err(|e| ConnectTransportError::Network(e.to_string()))?;
        Ok(Self { http, api_origin: origin_trim.to_owned(), ws_url: ws_trim.to_owned() })
    }

    /// `POST https://api.seaow.com/v1/connect/pair/create`.
    pub async fn create_pairing_code(
        &self,
        device_id: &str,
        device_name: &str,
        kind: DevicePlatform,
    ) -> Result<PairCreateResult, ConnectTransportError> {
        self.create_pairing_code_with_group(device_id, device_name, kind, None).await
    }

    /// `POST https://api.seaow.com/v1/connect/pair/create` attaching an existing paired group.
    pub async fn create_pairing_code_with_group(
        &self,
        device_id: &str,
        device_name: &str,
        kind: DevicePlatform,
        existing: Option<&ConnectCredentials>,
    ) -> Result<PairCreateResult, ConnectTransportError> {
        let dev_id = device_id.trim();
        if !is_valid_connect_id(dev_id) {
            return Err(ConnectProtocolError::InvalidIdentifier(dev_id.to_owned()).into());
        }
        let clean_name = sanitize_device_name(device_name);
        if clean_name.is_empty() {
            return Err(ConnectProtocolError::EmptyDeviceName.into());
        }
        let mut body = json!({ "deviceId": dev_id, "deviceName": clean_name, "platform": kind });
        if let Some(creds) = existing {
            validate_credentials(creds)?;
            body["groupId"] = json!(creds.group_id);
            body["deviceToken"] = json!(creds.device_token);
        }
        let mut parsed: PairCreateResult =
            send_json(self.http.post(format!("{}/v1/connect/pair/create", self.api_origin)).json(&body)).await?;
        parsed.devices = clean_devices(parsed.devices);
        Ok(parsed)
    }

    /// `POST https://api.seaow.com/v1/connect/pair/claim`.
    pub async fn claim_pairing_code(
        &self,
        code: &str,
        device_id: &str,
        device_name: &str,
        kind: DevicePlatform,
    ) -> Result<PairClaimResult, ConnectTransportError> {
        let normalized_code = extract_pair_code(code)
            .ok_or_else(|| ConnectTransportError::InvalidInput("invalid 6-char pair code".into()))?;
        let dev_id = device_id.trim();
        if !is_valid_connect_id(dev_id) {
            return Err(ConnectProtocolError::InvalidIdentifier(dev_id.to_owned()).into());
        }
        let clean_name = sanitize_device_name(device_name);
        if clean_name.is_empty() {
            return Err(ConnectProtocolError::EmptyDeviceName.into());
        }
        let body = json!({ "code": normalized_code, "deviceId": dev_id, "deviceName": clean_name, "platform": kind });
        let mut parsed: PairClaimResult =
            send_json(self.http.post(format!("{}/v1/connect/pair/claim", self.api_origin)).json(&body)).await?;
        parsed.devices = clean_devices(parsed.devices);
        Ok(parsed)
    }

    /// `GET https://api.seaow.com/v1/connect/devices?groupId=<group_id>`.
    pub async fn list_devices(&self, token: &ConnectCredentials) -> Result<ConnectDevicesResponse, ConnectTransportError> {
        validate_credentials(token)?;
        let url = format!("{}/v1/connect/devices?groupId={}", self.api_origin, percent_encode_query(&token.group_id));
        let req = self.http.get(url)
            .header(header::AUTHORIZATION, format!("Bearer {}", token.device_token))
            .header("X-Seaow-Device-Id", &token.device_id);
        let mut parsed: ConnectDevicesResponse = send_json(req).await?;
        parsed.devices = clean_devices(parsed.devices);
        Ok(parsed)
    }

    /// `DELETE https://api.seaow.com/v1/connect/devices/<target>?groupId=<group_id>`.
    pub async fn unlink_device(
        &self,
        token: &ConnectCredentials,
        target_device_id: &str,
    ) -> Result<ConnectDevicesResponse, ConnectTransportError> {
        validate_credentials(token)?;
        let target = target_device_id.trim();
        if !is_valid_connect_id(target) {
            return Err(ConnectProtocolError::InvalidIdentifier(target.to_owned()).into());
        }
        let url = format!(
            "{}/v1/connect/devices/{}?groupId={}",
            self.api_origin,
            percent_encode_query(target),
            percent_encode_query(&token.group_id)
        );
        let req = self.http.delete(url)
            .header(header::AUTHORIZATION, format!("Bearer {}", token.device_token))
            .header("X-Seaow-Device-Id", &token.device_id);
        let mut parsed: ConnectDevicesResponse = send_json(req).await?;
        parsed.devices = clean_devices(parsed.devices);
        Ok(parsed)
    }

    /// Opens a supervised WebSocket connection to `wss://api.seaow.com/v1/connect/ws` with
    /// bounded `mpsc` channels, 25s JSON ping heartbeat, and exponential backoff reconnection.
    pub fn connect_session_ws(&self, token: ConnectCredentials) -> Result<ConnectWsHandle, ConnectTransportError> {
        validate_credentials(&token)?;
        let ws_endpoint = build_connect_ws_url(&self.ws_url, &token.group_id, &token.device_id);
        let (outbound_tx, mut outbound_rx) = mpsc::channel::<ConnectClientFrame>(WS_CHANNEL_CAPACITY);
        let (inbound_tx, inbound_rx) = mpsc::channel::<ConnectWsEvent>(WS_CHANNEL_CAPACITY);
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        tokio::spawn(async move {
            let mut backoff_secs = INITIAL_BACKOFF_SECS;
            while !*shutdown_rx.borrow() && !inbound_tx.is_closed() {
                let Ok(mut req) = ws_endpoint.as_str().into_client_request() else { break };
                req.headers_mut().insert(ORIGIN, HeaderValue::from_static(CONNECT_ORIGIN_HEADER));
                if let Ok(auth) = HeaderValue::from_str(&format!("Bearer {}", token.device_token)) {
                    req.headers_mut().insert(AUTHORIZATION, auth);
                }
                let Ok((ws_stream, _)) = connect_async(req).await else {
                    let _ = inbound_tx.send(ConnectWsEvent::Disconnected { will_reconnect: true, reason: "connect_failed".into() }).await;
                    if sleep_or_shutdown(backoff_secs, &mut shutdown_rx).await { break; }
                    backoff_secs = next_backoff(backoff_secs);
                    continue;
                };
                let (mut sink, mut stream) = ws_stream.split();
                let auth_frame = ConnectClientFrame::Auth { token: token.device_token.clone(), device_name: token.device_name.clone() };
                if let Ok(text) = serde_json::to_string(&auth_frame) {
                    if sink.send(Message::Text(text.into())).await.is_err() {
                        backoff_secs = next_backoff(backoff_secs);
                        continue;
                    }
                }
                let _ = inbound_tx.send(ConnectWsEvent::Connected).await;
                let mut ping_interval = tokio::time::interval(WS_HEARTBEAT_INTERVAL);
                ping_interval.tick().await;
                let (mut auth_rejected, mut reason) = (false, "closed".to_owned());

                loop {
                    tokio::select! {
                        _ = shutdown_rx.changed() => { let _ = sink.send(Message::Close(None)).await; return; }
                        _ = ping_interval.tick() => {
                            if let Ok(text) = serde_json::to_string(&ConnectClientFrame::Ping) {
                                if sink.send(Message::Text(text.into())).await.is_err() { reason = "heartbeat_failed".into(); break; }
                            }
                        }
                        out = outbound_rx.recv() => match out {
                            Some(frame) => {
                                if let Ok(text) = serde_json::to_string(&frame) {
                                    if sink.send(Message::Text(text.into())).await.is_err() { reason = "send_failed".into(); break; }
                                }
                            }
                            None => { let _ = sink.send(Message::Close(None)).await; return; }
                        },
                        inc = stream.next() => match inc {
                            Some(Ok(Message::Text(txt))) => {
                                if let Ok(parsed) = serde_json::from_str::<ConnectServerFrame>(&txt) {
                                    if matches!(parsed, ConnectServerFrame::Welcome { .. }) { backoff_secs = INITIAL_BACKOFF_SECS; }
                                    if inbound_tx.send(ConnectWsEvent::Frame(parsed)).await.is_err() { return; }
                                }
                            }
                            Some(Ok(Message::Ping(p))) => { let _ = sink.send(Message::Pong(p)).await; }
                            Some(Ok(Message::Close(Some(cf)))) => {
                                let code = u16::from(cf.code);
                                if code == 4001 || code == 4003 {
                                    auth_rejected = true;
                                    let _ = inbound_tx.send(ConnectWsEvent::AuthRejected { code, reason: cf.reason.to_string() }).await;
                                    break;
                                }
                                reason = format!("close_{code}: {}", cf.reason);
                                break;
                            }
                            Some(Ok(Message::Close(None))) | None => break,
                            Some(Ok(_)) => {}
                            Some(Err(e)) => { reason = e.to_string(); break; }
                        }
                    }
                }
                if auth_rejected { break; }
                let _ = inbound_tx.send(ConnectWsEvent::Disconnected { will_reconnect: true, reason }).await;
                if sleep_or_shutdown(backoff_secs, &mut shutdown_rx).await { break; }
                backoff_secs = next_backoff(backoff_secs);
            }
        });

        Ok(ConnectWsHandle { outbound: outbound_tx, inbound: inbound_rx, shutdown: shutdown_tx })
    }
}

/// Validates a Listen Together room ID and pins the WebSocket relay URL strictly to
/// `wss://together.seaow.com/room/<room_id>` (or `ws://localhost:<port>/room/<room_id>` in dev).
pub fn build_together_ws_url(
    room_id: &str,
    relay_override: Option<&str>,
    allow_localhost: bool,
) -> Result<String, ConnectTransportError> {
    if !is_valid_room_id(room_id) {
        return Err(TogetherCryptoError::InvalidRoomId(room_id.to_owned()).into());
    }
    let pinned_origin = resolve_allowed_relay(relay_override, allow_localhost)?;
    Ok(format!("{pinned_origin}/room/{room_id}"))
}

/// Inbound events emitted by [`TogetherTransport`] after AES-256-GCM room AAD verification.
#[derive(Debug, Clone, PartialEq)]
pub enum TogetherWsEvent {
    Connected,
    Message(TogetherMessage),
    RejectedFrame(TogetherCryptoError),
    Disconnected { will_reconnect: bool, reason: String },
    RoomUnavailable { code: u16, reason: String },
}

/// End-to-end encrypted Listen Together WebSocket transport pinned strictly to
/// `wss://together.seaow.com` and wrapping [`TogetherRoomSession`].
pub struct TogetherTransport {
    relay_url: String,
    room_id: String,
    pub outbound: mpsc::Sender<TogetherMessagePayload>,
    pub inbound: mpsc::Receiver<TogetherWsEvent>,
    shutdown: watch::Sender<bool>,
}

impl TogetherTransport {
    /// Connects a Listen Together [`TogetherRoomSession`] strictly to `wss://together.seaow.com`.
    pub fn connect(session: TogetherRoomSession) -> Result<Self, ConnectTransportError> {
        Self::connect_with_relay(session, None, false)
    }

    /// Connects a Listen Together room with optional pinned relay override (`allow_localhost` must
    /// remain `false` in production builds).
    pub fn connect_with_relay(
        mut session: TogetherRoomSession,
        relay_override: Option<&str>,
        allow_localhost: bool,
    ) -> Result<Self, ConnectTransportError> {
        let room_id = session.room_id().to_owned();
        let relay_url = build_together_ws_url(&room_id, relay_override, allow_localhost)?;
        let (outbound_tx, mut outbound_rx) = mpsc::channel::<TogetherMessagePayload>(WS_CHANNEL_CAPACITY);
        let (inbound_tx, inbound_rx) = mpsc::channel::<TogetherWsEvent>(WS_CHANNEL_CAPACITY);
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let url_for_task = relay_url.clone();
        tokio::spawn(async move {
            let mut backoff_secs = INITIAL_BACKOFF_SECS;
            while !*shutdown_rx.borrow() && !inbound_tx.is_closed() {
                let Ok(mut req) = url_for_task.as_str().into_client_request() else { break };
                req.headers_mut().insert(ORIGIN, HeaderValue::from_static(TOGETHER_ORIGIN_HEADER));
                let Ok((ws_stream, _)) = connect_async(req).await else {
                    let _ = inbound_tx.send(TogetherWsEvent::Disconnected { will_reconnect: true, reason: "connect_failed".into() }).await;
                    if sleep_or_shutdown(backoff_secs, &mut shutdown_rx).await { break; }
                    backoff_secs = next_backoff(backoff_secs);
                    continue;
                };
                backoff_secs = INITIAL_BACKOFF_SECS;
                let (mut sink, mut stream) = ws_stream.split();
                if inbound_tx.send(TogetherWsEvent::Connected).await.is_err() {
                    let _ = sink.send(Message::Close(None)).await;
                    return;
                }
                let mut ping_interval = tokio::time::interval(WS_HEARTBEAT_INTERVAL);
                ping_interval.tick().await;
                let (mut fatal_room, mut reason) = (false, "closed".to_owned());

                loop {
                    tokio::select! {
                        _ = shutdown_rx.changed() => { let _ = sink.send(Message::Close(None)).await; return; }
                        _ = ping_interval.tick() => {
                            if sink.send(Message::Ping(Vec::new().into())).await.is_err() { reason = "heartbeat_failed".into(); break; }
                        }
                        out = outbound_rx.recv() => match out {
                            Some(payload) => match session.seal_message(payload).and_then(|e| e.to_wire_bytes()) {
                                Ok(wire) => if sink.send(Message::Binary(wire.into())).await.is_err() { reason = "send_failed".into(); break; },
                                Err(err) => { let _ = inbound_tx.send(TogetherWsEvent::RejectedFrame(err)).await; }
                            },
                            None => { let _ = sink.send(Message::Close(None)).await; return; }
                        },
                        inc = stream.next() => match inc {
                            Some(Ok(Message::Binary(bytes))) => {
                                let ev = if bytes.len() > TOGETHER_MAX_FRAME_BYTES {
                                    TogetherWsEvent::RejectedFrame(TogetherCryptoError::FrameTooLarge { len: bytes.len(), max: TOGETHER_MAX_FRAME_BYTES })
                                } else {
                                    match TogetherEnvelope::from_wire_bytes(&bytes).and_then(|env| session.open_message(&env)) {
                                        Ok(msg) => TogetherWsEvent::Message(msg),
                                        Err(err) => TogetherWsEvent::RejectedFrame(err),
                                    }
                                };
                                if inbound_tx.send(ev).await.is_err() { return; }
                            }
                            Some(Ok(Message::Ping(p))) => { let _ = sink.send(Message::Pong(p)).await; }
                            Some(Ok(Message::Close(Some(cf)))) => {
                                let code = u16::from(cf.code);
                                if code == 4003 {
                                    fatal_room = true;
                                    let _ = inbound_tx.send(TogetherWsEvent::RoomUnavailable { code, reason: cf.reason.to_string() }).await;
                                    break;
                                }
                                reason = format!("close_{code}: {}", cf.reason);
                                break;
                            }
                            Some(Ok(Message::Close(None))) | None => break,
                            Some(Ok(_)) => {}
                            Some(Err(e)) => { reason = e.to_string(); break; }
                        }
                    }
                }
                if fatal_room { break; }
                let _ = inbound_tx.send(TogetherWsEvent::Disconnected { will_reconnect: true, reason }).await;
                if sleep_or_shutdown(backoff_secs, &mut shutdown_rx).await { break; }
                backoff_secs = next_backoff(backoff_secs);
            }
        });

        Ok(Self { relay_url, room_id, outbound: outbound_tx, inbound: inbound_rx, shutdown: shutdown_tx })
    }

    pub fn relay_url(&self) -> &str { &self.relay_url }
    pub fn room_id(&self) -> &str { &self.room_id }
    pub async fn send(&self, payload: TogetherMessagePayload) -> Result<(), ConnectTransportError> {
        self.outbound.send(payload).await.map_err(|_| ConnectTransportError::Network("together transport closed".into()))
    }
    pub async fn recv(&mut self) -> Option<TogetherWsEvent> { self.inbound.recv().await }
    pub fn split(self) -> (mpsc::Sender<TogetherMessagePayload>, mpsc::Receiver<TogetherWsEvent>, watch::Sender<bool>) {
        (self.outbound, self.inbound, self.shutdown)
    }
    pub fn close(&self) { let _ = self.shutdown.send(true); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::together_e2e::{derive_from_short_room_code, derive_high_entropy_room_key, TogetherSenderRole};
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    #[test]
    fn together_relay_host_pinning_rejects_untrusted_relays_and_http() {
        let room = "AbCdEfGhIjKlMnOpQrStUv";
        assert_eq!(build_together_ws_url(room, None, false).unwrap(), format!("wss://together.seaow.com/room/{room}"));
        assert_eq!(build_together_ws_url(room, Some("wss://together.seaow.com/"), false).unwrap(), format!("wss://together.seaow.com/room/{room}"));
        for bad in ["ws://together.seaow.com", "wss://evil.example.com", "wss://together.seaow.com.evil.com", "ws://127.0.0.1:8080"] {
            assert!(matches!(build_together_ws_url(room, Some(bad), false), Err(ConnectTransportError::Crypto(TogetherCryptoError::InvalidRelayOrigin(_)))), "{bad}");
        }
        assert!(build_together_ws_url("short", None, false).is_err());
        assert_eq!(build_together_ws_url(room, Some("ws://127.0.0.1:9090"), true).unwrap(), format!("ws://127.0.0.1:9090/room/{room}"));
    }

    #[test]
    fn connect_endpoints_and_exponential_backoff_enforce_security_and_caps() {
        assert!(ConnectClient::with_endpoints("http://api.seaow.com", "ws://api.seaow.com/v1/connect/ws", false).is_err());
        assert!(ConnectClient::with_endpoints("https://api.seaow.com", "wss://api.seaow.com/v1/connect/ws", false).is_ok());
        assert_eq!((next_backoff(1), next_backoff(16), next_backoff(30)), (2, 30, 30));
    }

    #[tokio::test]
    async fn together_transport_seals_opens_e2e_frames_and_rejects_replay_and_tampering() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (s1, _) = listener.accept().await.unwrap();
            let (s2, _) = listener.accept().await.unwrap();
            let (mut ws1, mut ws2) = (accept_async(s1).await.unwrap(), accept_async(s2).await.unwrap());
            if let Some(Ok(Message::Binary(frame))) = ws1.next().await {
                let _ = ws2.send(Message::Binary(frame.clone())).await;
                let _ = ws2.send(Message::Binary(frame.clone())).await;
                let mut tampered = frame.to_vec();
                *tampered.last_mut().unwrap() ^= 0xFF;
                let _ = ws2.send(Message::Binary(tampered.into())).await;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        });

        let derived = derive_from_short_room_code("BN2G-XFRUK", None, false).unwrap();
        let key = derive_high_entropy_room_key(&derived.room_key.to_base64url(), &derived.room_id).unwrap();
        let leader = TogetherRoomSession::new(derived.room_id.clone(), key.clone(), "leader_1".into(), TogetherSenderRole::Leader).unwrap();
        let peer = TogetherRoomSession::new(derived.room_id, key, "peer_2".into(), TogetherSenderRole::Peer).unwrap();

        let relay = format!("ws://127.0.0.1:{port}");
        let mut t_leader = TogetherTransport::connect_with_relay(leader, Some(&relay), true).unwrap();
        let mut t_peer = TogetherTransport::connect_with_relay(peer, Some(&relay), true).unwrap();
        assert_eq!(t_leader.recv().await, Some(TogetherWsEvent::Connected));
        assert_eq!(t_peer.recv().await, Some(TogetherWsEvent::Connected));

        t_leader.send(TogetherMessagePayload::Transport { playing: true, position: 42.5 }).await.unwrap();
        match t_peer.recv().await {
            Some(TogetherWsEvent::Message(m)) => {
                assert_eq!((m.from.as_str(), m.seq), ("leader_1", 1));
                assert_eq!(m.payload, TogetherMessagePayload::Transport { playing: true, position: 42.5 });
            }
            other => panic!("expected authentic decrypted message, got {other:?}"),
        }
        assert!(matches!(t_peer.recv().await, Some(TogetherWsEvent::RejectedFrame(TogetherCryptoError::InvalidSequence { seq: 1, .. }))));
        assert!(matches!(t_peer.recv().await, Some(TogetherWsEvent::RejectedFrame(TogetherCryptoError::AuthenticationFailed))));
        t_leader.close();
        t_peer.close();
        let _ = server.await;
    }
}
