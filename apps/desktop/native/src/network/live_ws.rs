//! Live `iced::Subscription` WebSocket bridges for Seaow Connect (`wss://api.seaow.com`) and
//! end-to-end encrypted Listen Together rooms (`wss://together.seaow.com`).
//!
//! Wraps `seaowcore::connect::{ConnectClient, TogetherTransport}` inside pure-Rust async streams
//! with shared bounded outbound senders so `AppState` pushes transport snapshots and E2E frames
//! without blocking the UI thread.

use std::sync::{Arc, Mutex};

use iced::futures::SinkExt;
use iced::{stream, Subscription};
use seaowcore::connect::{
    derive_from_short_room_code, ConnectClient, ConnectClientFrame, ConnectCredentials,
    TogetherMessagePayload, TogetherRoomSession, TogetherSenderRole, TogetherTransport,
    TogetherWsEvent,
};
use tokio::sync::mpsc;

use crate::state::Message;

/// Shared outbound channel slots populated by active Connect and Listen Together WS subscriptions.
#[derive(Debug, Default, Clone)]
pub struct LiveWsSenders {
    connect_tx: Arc<Mutex<Option<mpsc::Sender<ConnectClientFrame>>>>,
    together_tx: Arc<Mutex<Option<mpsc::Sender<TogetherMessagePayload>>>>,
}

impl LiveWsSenders {
    pub fn set_connect_sender(&self, tx: Option<mpsc::Sender<ConnectClientFrame>>) {
        *self.connect_tx.lock().unwrap_or_else(|e| e.into_inner()) = tx;
    }

    pub fn set_together_sender(&self, tx: Option<mpsc::Sender<TogetherMessagePayload>>) {
        *self.together_tx.lock().unwrap_or_else(|e| e.into_inner()) = tx;
    }

    /// Best-effort non-blocking dispatch of an outbound Seaow Connect frame over the live WS.
    pub fn try_send_connect(&self, frame: ConnectClientFrame) {
        if let Some(tx) = self
            .connect_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = tx.try_send(frame);
        }
    }

    /// Best-effort non-blocking dispatch of a Listen Together payload (sealed E2E inside `TogetherTransport`).
    pub fn try_send_together(&self, payload: TogetherMessagePayload) {
        if let Some(tx) = self
            .together_tx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = tx.try_send(payload);
        }
    }
}

/// Serializable subscription key identifying an active Listen Together live WebSocket relay.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TogetherWsSpec {
    pub canonical_code: String,
    pub member_id: String,
    pub display_name: String,
    pub is_leader: bool,
}

/// Builds a live `iced::Subscription` driving `ConnectClient::connect_session_ws`.
pub fn connect_ws_subscription(
    client: Arc<ConnectClient>,
    creds: ConnectCredentials,
    senders: LiveWsSenders,
) -> Subscription<Message> {
    let sub_key = format!("connect_ws:{}:{}", creds.group_id, creds.device_id);
    Subscription::run_with_id(
        sub_key,
        stream::channel(64, move |mut output| async move {
            let Ok(handle) = client.connect_session_ws(creds) else {
                return;
            };
            let (outbound, mut inbound, shutdown) = handle.split();
            senders.set_connect_sender(Some(outbound));

            while let Some(ev) = inbound.recv().await {
                if output
                    .send(Message::ConnectWsEventReceived(ev))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            let _ = shutdown.send(true);
            senders.set_connect_sender(None);
        }),
    )
}

/// Builds a live `iced::Subscription` driving E2E `TogetherTransport::connect`.
pub fn together_ws_subscription(
    spec: TogetherWsSpec,
    senders: LiveWsSenders,
) -> Subscription<Message> {
    let sub_key = format!("together_ws:{}:{}", spec.canonical_code, spec.member_id);
    Subscription::run_with_id(
        sub_key,
        stream::channel(64, move |mut output| async move {
            let role = if spec.is_leader {
                TogetherSenderRole::Leader
            } else {
                TogetherSenderRole::Peer
            };
            let derived = match derive_from_short_room_code(&spec.canonical_code, None, false) {
                Ok(d) => d,
                Err(_) => return,
            };
            let session = match TogetherRoomSession::new(
                derived.room_id,
                derived.room_key,
                spec.member_id.clone(),
                role,
            ) {
                Ok(s) => s,
                Err(_) => return,
            };
            let Ok(mut transport) = TogetherTransport::connect(session) else {
                return;
            };
            let out_tx = transport.outbound.clone();
            senders.set_together_sender(Some(out_tx.clone()));

            // Announce presence inside the encrypted E2E room upon connecting.
            let _ = out_tx
                .send(TogetherMessagePayload::Hello {
                    name: spec.display_name.clone(),
                })
                .await;

            while let Some(ev) = transport.inbound.recv().await {
                let is_fatal = matches!(ev, TogetherWsEvent::RoomUnavailable { .. });
                if output
                    .send(Message::TogetherWsEventReceived(ev))
                    .await
                    .is_err()
                {
                    break;
                }
                if is_fatal {
                    break;
                }
            }
            let _ = out_tx.send(TogetherMessagePayload::Bye).await;
            transport.close();
            senders.set_together_sender(None);
        }),
    )
}
