//! Real HTTPS/WebSocket transport for Seaow Connect (`api.seaow.com`), re-exporting
//! [`TogetherTransport`] from [`super::together_transport`].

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
use super::together_e2e::TogetherCryptoError;

pub use super::together_transport::{build_together_ws_url, TogetherTransport, TogetherWsEvent};

const CONNECT_USER_AGENT: &str = "SeaowMusic/1.1.0 (https://music.seaow.com)";
const CONNECT_ORIGIN_HEADER: &str = "https://music.seaow.com";
pub(super) const WS_CHANNEL_CAPACITY: usize = 64;
pub(super) const WS_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
pub(super) const INITIAL_BACKOFF_SECS: u64 = 1;
const MAX_BACKOFF_SECS: u64 = 30;

/// Errors returned by Seaow Connect REST / WebSocket and Listen Together transports.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConnectTransportError {
    #[error("Please check your device pairing details and try again.")]
    InvalidInput(String),
    #[error("This device is no longer linked. Please pair it again.")]
    Unauthorized,
    #[error("Too many requests. Please wait a moment and try again.")]
    RateLimited { retry_after_secs: u64 },
    #[error("Device sync is temporarily unavailable.")]
    HttpStatus { status: u16, error: String },
    #[error("Unable to reach device sync service. Check your internet connection.")]
    Network(String),
    #[error("Unexpected response from device sync service.")]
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
        self.outbound
            .send(frame)
            .await
            .map_err(|_| ConnectTransportError::Network("Device sync connection closed.".into()))
    }
    pub async fn recv(&mut self) -> Option<ConnectWsEvent> {
        self.inbound.recv().await
    }
    pub fn split(
        self,
    ) -> (
        mpsc::Sender<ConnectClientFrame>,
        mpsc::Receiver<ConnectWsEvent>,
        watch::Sender<bool>,
    ) {
        (self.outbound, self.inbound, self.shutdown)
    }
    pub fn close(&self) {
        let _ = self.shutdown.send(true);
    }
}

/// Pure-Rust Seaow Connect REST and WebSocket transport client (`api.seaow.com`).
#[derive(Clone)]
pub struct ConnectClient {
    http: Client,
    api_origin: String,
    ws_url: String,
}

impl Default for ConnectClient {
    fn default() -> Self {
        Self::new()
    }
}

pub(super) fn next_backoff(current_secs: u64) -> u64 {
    current_secs
        .saturating_mul(2)
        .clamp(INITIAL_BACKOFF_SECS, MAX_BACKOFF_SECS)
}

pub(super) async fn sleep_or_shutdown(secs: u64, shutdown_rx: &mut watch::Receiver<bool>) -> bool {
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
        return Err(ConnectTransportError::InvalidInput(
            "Invalid device credentials.".into(),
        ));
    }
    Ok(())
}

fn clean_devices(devices: Vec<DeviceDescriptor>) -> Vec<DeviceDescriptor> {
    devices
        .into_iter()
        .filter_map(|d| d.sanitized().ok())
        .collect()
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
            .unwrap_or_else(|| status.canonical_reason().unwrap_or("unavailable").to_owned());
        return Err(ConnectTransportError::HttpStatus {
            status: status.as_u16(),
            error,
        });
    }
    resp.json::<T>()
        .await
        .map_err(|e| ConnectTransportError::Json(e.to_string()))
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
    pub fn with_endpoints(
        api_origin: &str,
        ws_url: &str,
        allow_localhost: bool,
    ) -> Result<Self, ConnectTransportError> {
        let origin_trim = api_origin.trim().trim_end_matches('/');
        let ws_trim = ws_url.trim().trim_end_matches('/');
        let https_ok = origin_trim.starts_with("https://") && ws_trim.starts_with("wss://");
        let local_ok = allow_localhost
            && (origin_trim.starts_with("http://127.0.0.1:")
                || origin_trim.starts_with("http://localhost:"))
            && (ws_trim.starts_with("ws://127.0.0.1:") || ws_trim.starts_with("ws://localhost:"));
        if !https_ok && !local_ok {
            return Err(ConnectTransportError::InvalidInput(
                "Secure connection is required for device sync.".into(),
            ));
        }
        let mut builder = Client::builder()
            .user_agent(CONNECT_USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .tcp_nodelay(true);
        if https_ok {
            builder = builder
                .https_only(true)
                .min_tls_version(reqwest::tls::Version::TLS_1_2);
        }
        let http = builder
            .build()
            .map_err(|e| ConnectTransportError::Network(e.to_string()))?;
        Ok(Self {
            http,
            api_origin: origin_trim.to_owned(),
            ws_url: ws_trim.to_owned(),
        })
    }

    /// `POST https://api.seaow.com/v1/connect/pair/create`.
    pub async fn create_pairing_code(
        &self,
        device_id: &str,
        device_name: &str,
        kind: DevicePlatform,
    ) -> Result<PairCreateResult, ConnectTransportError> {
        self.create_pairing_code_with_group(device_id, device_name, kind, None)
            .await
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
        let mut parsed: PairCreateResult = send_json(
            self.http
                .post(format!("{}/v1/connect/pair/create", self.api_origin))
                .json(&body),
        )
        .await?;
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
        let normalized_code = extract_pair_code(code).ok_or_else(|| {
            ConnectTransportError::InvalidInput("Invalid 6-character pairing code.".into())
        })?;
        let dev_id = device_id.trim();
        if !is_valid_connect_id(dev_id) {
            return Err(ConnectProtocolError::InvalidIdentifier(dev_id.to_owned()).into());
        }
        let clean_name = sanitize_device_name(device_name);
        if clean_name.is_empty() {
            return Err(ConnectProtocolError::EmptyDeviceName.into());
        }
        let body = json!({
            "code": normalized_code,
            "deviceId": dev_id,
            "deviceName": clean_name,
            "platform": kind
        });
        let mut parsed: PairClaimResult = send_json(
            self.http
                .post(format!("{}/v1/connect/pair/claim", self.api_origin))
                .json(&body),
        )
        .await?;
        parsed.devices = clean_devices(parsed.devices);
        Ok(parsed)
    }

    /// `GET https://api.seaow.com/v1/connect/devices?groupId=<group_id>`.
    pub async fn list_devices(
        &self,
        token: &ConnectCredentials,
    ) -> Result<ConnectDevicesResponse, ConnectTransportError> {
        validate_credentials(token)?;
        let url = format!(
            "{}/v1/connect/devices?groupId={}",
            self.api_origin,
            percent_encode_query(&token.group_id)
        );
        let req = self
            .http
            .get(url)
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
        let req = self
            .http
            .delete(url)
            .header(header::AUTHORIZATION, format!("Bearer {}", token.device_token))
            .header("X-Seaow-Device-Id", &token.device_id);
        let mut parsed: ConnectDevicesResponse = send_json(req).await?;
        parsed.devices = clean_devices(parsed.devices);
        Ok(parsed)
    }

    /// Opens a supervised WebSocket connection to `wss://api.seaow.com/v1/connect/ws` with
    /// bounded `mpsc` channels, 25s ping heartbeat, and exponential backoff reconnection.
    pub fn connect_session_ws(
        &self,
        token: ConnectCredentials,
    ) -> Result<ConnectWsHandle, ConnectTransportError> {
        validate_credentials(&token)?;
        let ws_endpoint = build_connect_ws_url(&self.ws_url, &token.group_id, &token.device_id);
        let (outbound_tx, mut outbound_rx) =
            mpsc::channel::<ConnectClientFrame>(WS_CHANNEL_CAPACITY);
        let (inbound_tx, inbound_rx) = mpsc::channel::<ConnectWsEvent>(WS_CHANNEL_CAPACITY);
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        tokio::spawn(async move {
            let mut backoff_secs = INITIAL_BACKOFF_SECS;
            while !*shutdown_rx.borrow() && !inbound_tx.is_closed() {
                let Ok(mut req) = ws_endpoint.as_str().into_client_request() else {
                    break;
                };
                req.headers_mut()
                    .insert(ORIGIN, HeaderValue::from_static(CONNECT_ORIGIN_HEADER));
                if let Ok(auth) = HeaderValue::from_str(&format!("Bearer {}", token.device_token)) {
                    req.headers_mut().insert(AUTHORIZATION, auth);
                }
                let Ok((ws_stream, _)) = connect_async(req).await else {
                    let _ = inbound_tx
                        .send(ConnectWsEvent::Disconnected {
                            will_reconnect: true,
                            reason: "Connection interrupted. Reconnecting...".into(),
                        })
                        .await;
                    if sleep_or_shutdown(backoff_secs, &mut shutdown_rx).await {
                        break;
                    }
                    backoff_secs = next_backoff(backoff_secs);
                    continue;
                };
                let (mut sink, mut stream) = ws_stream.split();
                let auth_frame = ConnectClientFrame::Auth {
                    token: token.device_token.clone(),
                    device_name: token.device_name.clone(),
                };
                if let Ok(text) = serde_json::to_string(&auth_frame) {
                    if sink.send(Message::Text(text.into())).await.is_err() {
                        backoff_secs = next_backoff(backoff_secs);
                        continue;
                    }
                }
                let _ = inbound_tx.send(ConnectWsEvent::Connected).await;
                let mut ping_interval = tokio::time::interval(WS_HEARTBEAT_INTERVAL);
                ping_interval.tick().await;
                let (mut auth_rejected, mut reason) = (false, "Connection closed.".to_owned());

                loop {
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            let _ = sink.send(Message::Close(None)).await;
                            return;
                        }
                        _ = ping_interval.tick() => {
                            if let Ok(text) = serde_json::to_string(&ConnectClientFrame::Ping) {
                                if sink.send(Message::Text(text.into())).await.is_err() {
                                    reason = "Connection lost. Reconnecting...".into();
                                    break;
                                }
                            }
                        }
                        out = outbound_rx.recv() => match out {
                            Some(frame) => {
                                if let Ok(text) = serde_json::to_string(&frame) {
                                    if sink.send(Message::Text(text.into())).await.is_err() {
                                        reason = "Unable to send device update.".into();
                                        break;
                                    }
                                }
                            }
                            None => {
                                let _ = sink.send(Message::Close(None)).await;
                                return;
                            }
                        },
                        inc = stream.next() => match inc {
                            Some(Ok(Message::Text(txt))) => {
                                if let Ok(parsed) = serde_json::from_str::<ConnectServerFrame>(&txt) {
                                    if matches!(parsed, ConnectServerFrame::Welcome { .. }) {
                                        backoff_secs = INITIAL_BACKOFF_SECS;
                                    }
                                    if inbound_tx.send(ConnectWsEvent::Frame(parsed)).await.is_err() {
                                        return;
                                    }
                                }
                            }
                            Some(Ok(Message::Ping(p))) => {
                                let _ = sink.send(Message::Pong(p)).await;
                            }
                            Some(Ok(Message::Close(Some(cf)))) => {
                                let code = u16::from(cf.code);
                                if code == 4001 || code == 4003 {
                                    auth_rejected = true;
                                    let _ = inbound_tx
                                        .send(ConnectWsEvent::AuthRejected {
                                            code,
                                            reason: "This device is no longer linked.".into(),
                                        })
                                        .await;
                                    break;
                                }
                                reason = "Device sync disconnected.".into();
                                break;
                            }
                            Some(Ok(Message::Close(None))) | None => break,
                            Some(Ok(_)) => {}
                            Some(Err(_)) => {
                                reason = "Connection interrupted.".into();
                                break;
                            }
                        }
                    }
                }
                if auth_rejected {
                    break;
                }
                let _ = inbound_tx
                    .send(ConnectWsEvent::Disconnected {
                        will_reconnect: true,
                        reason,
                    })
                    .await;
                if sleep_or_shutdown(backoff_secs, &mut shutdown_rx).await {
                    break;
                }
                backoff_secs = next_backoff(backoff_secs);
            }
        });

        Ok(ConnectWsHandle {
            outbound: outbound_tx,
            inbound: inbound_rx,
            shutdown: shutdown_tx,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_endpoints_and_exponential_backoff_enforce_security_and_caps() {
        assert!(
            ConnectClient::with_endpoints("http://api.seaow.com", "ws://api.seaow.com/v1/connect/ws", false)
                .is_err()
        );
        assert!(
            ConnectClient::with_endpoints(
                "https://api.seaow.com",
                "wss://api.seaow.com/v1/connect/ws",
                false
            )
            .is_ok()
        );
        assert_eq!((next_backoff(1), next_backoff(16), next_backoff(30)), (2, 30, 30));
    }
}
