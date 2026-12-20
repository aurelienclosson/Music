//! Live WebSocket event queue managers for Seaow Connect and end-to-end encrypted Listen Together
//! rooms inside [`super::runtime::FfiSeaowRuntime`].
//!
//! Enforces these invariants:
//! - Inbound WebSocket events are serialized to stable camelCase JSON envelopes and buffered in a
//!   thread-safe bounded `Mutex<VecDeque<String>>` (cap 256, dropping oldest on overflow) so
//!   Android Kotlin callers can poll non-blockingly from `Dispatchers.IO`.
//! - Outbound sends clone the `mpsc::Sender` outside any mutex lock and enforce a 2-second timeout.
//! - Non-test builds force `allow_localhost = false` on Listen Together sessions so production
//!   binaries stay cryptographically pinned to `wss://together.seaow.com`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::connect::{
    ConnectClient, ConnectClientFrame, ConnectCredentials, ConnectWsEvent, TogetherMessagePayload,
    TogetherRoomKey, TogetherRoomSession, TogetherSenderRole, TogetherTransport, TogetherWsEvent,
};

use super::runtime_types::{map_connect_err, FfiCoreError};

const MAX_WS_EVENT_QUEUE: usize = 256;
const WS_SEND_TIMEOUT: Duration = Duration::from_secs(2);

fn push_bounded(queue: &Mutex<VecDeque<String>>, item: String) {
    let mut guard = queue.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= MAX_WS_EVENT_QUEUE {
        guard.pop_front();
    }
    guard.push_back(item);
}

fn drain_queue(queue: &Mutex<VecDeque<String>>) -> Vec<String> {
    let mut guard = queue.lock().unwrap_or_else(|e| e.into_inner());
    guard.drain(..).collect()
}

pub(crate) fn encode_connect_ws_event(event: ConnectWsEvent) -> String {
    match event {
        ConnectWsEvent::Connected => json!({ "event": "connected" }).to_string(),
        ConnectWsEvent::Frame(frame) => json!({ "event": "frame", "frame": frame }).to_string(),
        ConnectWsEvent::Disconnected {
            will_reconnect,
            reason,
        } => json!({
            "event": "disconnected",
            "willReconnect": will_reconnect,
            "reason": reason,
        })
        .to_string(),
        ConnectWsEvent::AuthRejected { code, reason } => json!({
            "event": "authRejected",
            "code": code,
            "reason": reason,
        })
        .to_string(),
    }
}

pub(crate) fn encode_together_ws_event(event: TogetherWsEvent) -> String {
    match event {
        TogetherWsEvent::Connected => json!({ "event": "connected" }).to_string(),
        TogetherWsEvent::Message(message) => {
            json!({ "event": "message", "message": message }).to_string()
        }
        TogetherWsEvent::RejectedFrame(err) => json!({
            "event": "rejectedFrame",
            "reason": err.to_string(),
        })
        .to_string(),
        TogetherWsEvent::Disconnected {
            will_reconnect,
            reason,
        } => json!({
            "event": "disconnected",
            "willReconnect": will_reconnect,
            "reason": reason,
        })
        .to_string(),
        TogetherWsEvent::RoomUnavailable { code, reason } => json!({
            "event": "roomUnavailable",
            "code": code,
            "reason": reason,
        })
        .to_string(),
    }
}

/// Active Seaow Connect WebSocket bridge storing outbound sender, shutdown trigger, and bounded
/// inbound JSON event queue.
pub(crate) struct ConnectWsSlot {
    outbound: mpsc::Sender<ConnectClientFrame>,
    shutdown: watch::Sender<bool>,
    events: Arc<Mutex<VecDeque<String>>>,
    pump_task: JoinHandle<()>,
}

impl ConnectWsSlot {
    pub(crate) fn start(
        tokio_rt: &Runtime,
        connect: &ConnectClient,
        creds: ConnectCredentials,
    ) -> Result<Self, FfiCoreError> {
        let _enter = tokio_rt.enter();
        let handle = connect.connect_session_ws(creds).map_err(map_connect_err)?;
        let (outbound, mut inbound, shutdown) = handle.split();
        let events = Arc::new(Mutex::new(VecDeque::with_capacity(32)));
        let events_bg = Arc::clone(&events);
        let pump_task = tokio_rt.spawn(async move {
            while let Some(ev) = inbound.recv().await {
                push_bounded(&events_bg, encode_connect_ws_event(ev));
            }
        });
        Ok(Self {
            outbound,
            shutdown,
            events,
            pump_task,
        })
    }

    pub(crate) fn sender(&self) -> mpsc::Sender<ConnectClientFrame> {
        self.outbound.clone()
    }

    pub(crate) fn poll_events(&self) -> Vec<String> {
        drain_queue(&self.events)
    }

    pub(crate) fn stop(self) {
        let _ = self.shutdown.send(true);
        self.pump_task.abort();
    }
}

pub(crate) fn send_connect_frame(
    tokio_rt: &Runtime,
    sender: mpsc::Sender<ConnectClientFrame>,
    frame: ConnectClientFrame,
) -> Result<(), FfiCoreError> {
    tokio_rt.block_on(async move {
        match tokio::time::timeout(WS_SEND_TIMEOUT, sender.send(frame)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err(FfiCoreError::Network {
                reason: "Device sync connection closed.".into(),
            }),
            Err(_) => Err(FfiCoreError::Network {
                reason: "Device sync request timed out.".into(),
            }),
        }
    })
}

/// JSON configuration accepted by `FfiSeaowRuntime::together_ws_start`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TogetherWsStartConfig {
    pub room_id: String,
    pub room_key_base64url: String,
    pub local_sender_id: String,
    pub role: TogetherSenderRole,
    #[serde(default)]
    pub relay_override: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub allow_localhost: bool,
}

/// Active Listen Together E2E WebSocket bridge storing outbound sender, shutdown trigger, and
/// bounded inbound JSON event queue.
pub(crate) struct TogetherWsSlot {
    outbound: mpsc::Sender<TogetherMessagePayload>,
    shutdown: watch::Sender<bool>,
    events: Arc<Mutex<VecDeque<String>>>,
    pump_task: JoinHandle<()>,
}

impl TogetherWsSlot {
    pub(crate) fn start(
        tokio_rt: &Runtime,
        cfg: TogetherWsStartConfig,
    ) -> Result<Self, FfiCoreError> {
        let key = TogetherRoomKey::from_base64url(&cfg.room_key_base64url)
            .map_err(|e| FfiCoreError::Crypto {
                reason: e.to_string(),
            })?;
        let session = TogetherRoomSession::new(cfg.room_id, key, cfg.local_sender_id, cfg.role)
            .map_err(|e| FfiCoreError::InvalidArgument {
                reason: e.to_string(),
            })?;

        #[cfg(test)]
        let allow_localhost = cfg.allow_localhost;
        #[cfg(not(test))]
        let allow_localhost = false;

        let _enter = tokio_rt.enter();
        let transport = TogetherTransport::connect_with_relay(
            session,
            cfg.relay_override.as_deref(),
            allow_localhost,
        )
        .map_err(map_connect_err)?;
        let (outbound, mut inbound, shutdown) = transport.split();
        let events = Arc::new(Mutex::new(VecDeque::with_capacity(32)));
        let events_bg = Arc::clone(&events);
        let pump_task = tokio_rt.spawn(async move {
            while let Some(ev) = inbound.recv().await {
                push_bounded(&events_bg, encode_together_ws_event(ev));
            }
        });
        Ok(Self {
            outbound,
            shutdown,
            events,
            pump_task,
        })
    }

    pub(crate) fn sender(&self) -> mpsc::Sender<TogetherMessagePayload> {
        self.outbound.clone()
    }

    pub(crate) fn poll_events(&self) -> Vec<String> {
        drain_queue(&self.events)
    }

    pub(crate) fn stop(self) {
        let _ = self.shutdown.send(true);
        self.pump_task.abort();
    }
}

pub(crate) fn send_together_payload(
    tokio_rt: &Runtime,
    sender: mpsc::Sender<TogetherMessagePayload>,
    payload: TogetherMessagePayload,
) -> Result<(), FfiCoreError> {
    tokio_rt.block_on(async move {
        match tokio::time::timeout(WS_SEND_TIMEOUT, sender.send(payload)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err(FfiCoreError::Network {
                reason: "Listen Together connection closed.".into(),
            }),
            Err(_) => Err(FfiCoreError::Network {
                reason: "Listen Together request timed out.".into(),
            }),
        }
    })
}
