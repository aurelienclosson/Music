//! Supervised WebSocket transport for Listen Together rooms (`wss://together.seaow.com`),
//! supporting both owned and shared (`Arc<Mutex<TogetherRoomSession>>`) session state so UI and
//! background loops share a single monotonic `outgoing_seq` and [`super::TogetherRoomSnapshot`].

use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::header::HeaderValue, http::header::ORIGIN, Message},
};

use super::together_e2e::{
    is_valid_room_id, resolve_allowed_relay, TogetherCryptoError, TogetherEnvelope,
    TogetherMessage, TogetherMessagePayload, TogetherRoomSession, TOGETHER_MAX_FRAME_BYTES,
};
use super::transport::{
    next_backoff, sleep_or_shutdown, ConnectTransportError, INITIAL_BACKOFF_SECS,
    WS_CHANNEL_CAPACITY, WS_HEARTBEAT_INTERVAL,
};

const TOGETHER_ORIGIN_HEADER: &str = "https://tauri.localhost";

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

/// Inbound events emitted by [`TogetherTransport`] after room verification.
#[derive(Debug, Clone, PartialEq)]
pub enum TogetherWsEvent {
    Connected,
    Message(TogetherMessage),
    RejectedFrame(TogetherCryptoError),
    Disconnected { will_reconnect: bool, reason: String },
    RoomUnavailable { code: u16, reason: String },
}

/// Listen Together WebSocket transport pinned strictly to `wss://together.seaow.com` and
/// wrapping a shared or owned [`TogetherRoomSession`].
pub struct TogetherTransport {
    relay_url: String,
    room_id: String,
    session: Arc<Mutex<TogetherRoomSession>>,
    pub outbound: mpsc::Sender<TogetherMessagePayload>,
    pub inbound: mpsc::Receiver<TogetherWsEvent>,
    shutdown: watch::Sender<bool>,
}

impl TogetherTransport {
    /// Connects an owned [`TogetherRoomSession`] strictly to `wss://together.seaow.com`.
    pub fn connect(session: TogetherRoomSession) -> Result<Self, ConnectTransportError> {
        Self::connect_with_relay(session, None, false)
    }

    /// Connects an owned [`TogetherRoomSession`] with optional pinned relay override.
    pub fn connect_with_relay(
        session: TogetherRoomSession,
        relay_override: Option<&str>,
        allow_localhost: bool,
    ) -> Result<Self, ConnectTransportError> {
        Self::connect_shared_with_relay(Arc::new(Mutex::new(session)), relay_override, allow_localhost)
    }

    /// Connects a shared [`TogetherRoomSession`] strictly to `wss://together.seaow.com`.
    pub fn connect_shared(
        session: Arc<Mutex<TogetherRoomSession>>,
    ) -> Result<Self, ConnectTransportError> {
        Self::connect_shared_with_relay(session, None, false)
    }

    /// Connects a shared [`TogetherRoomSession`] with optional pinned relay override.
    pub fn connect_shared_with_relay(
        session: Arc<Mutex<TogetherRoomSession>>,
        relay_override: Option<&str>,
        allow_localhost: bool,
    ) -> Result<Self, ConnectTransportError> {
        let room_id = session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .room_id()
            .to_owned();
        let relay_url = build_together_ws_url(&room_id, relay_override, allow_localhost)?;
        let (outbound_tx, mut outbound_rx) =
            mpsc::channel::<TogetherMessagePayload>(WS_CHANNEL_CAPACITY);
        let (inbound_tx, inbound_rx) = mpsc::channel::<TogetherWsEvent>(WS_CHANNEL_CAPACITY);
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let url_for_task = relay_url.clone();
        let session_bg = Arc::clone(&session);
        tokio::spawn(async move {
            let mut backoff_secs = INITIAL_BACKOFF_SECS;
            while !*shutdown_rx.borrow() && !inbound_tx.is_closed() {
                let Ok(mut req) = url_for_task.as_str().into_client_request() else {
                    break;
                };
                req.headers_mut()
                    .insert(ORIGIN, HeaderValue::from_static(TOGETHER_ORIGIN_HEADER));
                let Ok((ws_stream, _)) = connect_async(req).await else {
                    let _ = inbound_tx
                        .send(TogetherWsEvent::Disconnected {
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
                backoff_secs = INITIAL_BACKOFF_SECS;
                let (mut sink, mut stream) = ws_stream.split();
                if inbound_tx.send(TogetherWsEvent::Connected).await.is_err() {
                    let _ = sink.send(Message::Close(None)).await;
                    return;
                }
                let mut ping_interval = tokio::time::interval(WS_HEARTBEAT_INTERVAL);
                ping_interval.tick().await;
                let (mut fatal_room, mut reason) = (false, "Connection closed.".to_owned());

                loop {
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            let _ = sink.send(Message::Close(None)).await;
                            return;
                        }
                        _ = ping_interval.tick() => {
                            if sink.send(Message::Ping(Vec::new().into())).await.is_err() {
                                reason = "Connection lost. Reconnecting...".into();
                                break;
                            }
                        }
                        out = outbound_rx.recv() => match out {
                            Some(payload) => {
                                let sealed = {
                                    let mut guard = session_bg.lock().unwrap_or_else(|e| e.into_inner());
                                    guard.seal_message(payload).and_then(|e| e.to_wire_bytes())
                                };
                                match sealed {
                                    Ok(wire) => {
                                        if sink.send(Message::Binary(wire.into())).await.is_err() {
                                            reason = "Unable to send room update.".into();
                                            break;
                                        }
                                    }
                                    Err(err) => {
                                        let _ = inbound_tx.send(TogetherWsEvent::RejectedFrame(err)).await;
                                    }
                                }
                            }
                            None => {
                                let _ = sink.send(Message::Close(None)).await;
                                return;
                            }
                        },
                        inc = stream.next() => match inc {
                            Some(Ok(Message::Binary(bytes))) => {
                                let ev = if bytes.len() > TOGETHER_MAX_FRAME_BYTES {
                                    TogetherWsEvent::RejectedFrame(TogetherCryptoError::FrameTooLarge {
                                        len: bytes.len(),
                                        max: TOGETHER_MAX_FRAME_BYTES,
                                    })
                                } else {
                                    let opened = TogetherEnvelope::from_wire_bytes(&bytes).and_then(|env| {
                                        let mut guard = session_bg.lock().unwrap_or_else(|e| e.into_inner());
                                        guard.open_message(&env)
                                    });
                                    match opened {
                                        Ok(msg) => TogetherWsEvent::Message(msg),
                                        Err(err) => TogetherWsEvent::RejectedFrame(err),
                                    }
                                };
                                if inbound_tx.send(ev).await.is_err() {
                                    return;
                                }
                            }
                            Some(Ok(Message::Ping(p))) => {
                                let _ = sink.send(Message::Pong(p)).await;
                            }
                            Some(Ok(Message::Close(Some(cf)))) => {
                                let code = u16::from(cf.code);
                                if code == 4003 {
                                    fatal_room = true;
                                    let _ = inbound_tx
                                        .send(TogetherWsEvent::RoomUnavailable {
                                            code,
                                            reason: "This Listen Together room is unavailable.".into(),
                                        })
                                        .await;
                                    break;
                                }
                                reason = "Listen Together session disconnected.".into();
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
                if fatal_room {
                    break;
                }
                let _ = inbound_tx
                    .send(TogetherWsEvent::Disconnected {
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

        Ok(Self {
            relay_url,
            room_id,
            session,
            outbound: outbound_tx,
            inbound: inbound_rx,
            shutdown: shutdown_tx,
        })
    }

    pub fn relay_url(&self) -> &str {
        &self.relay_url
    }

    pub fn room_id(&self) -> &str {
        &self.room_id
    }

    pub fn session(&self) -> &Arc<Mutex<TogetherRoomSession>> {
        &self.session
    }

    pub async fn send(&self, payload: TogetherMessagePayload) -> Result<(), ConnectTransportError> {
        self.outbound
            .send(payload)
            .await
            .map_err(|_| ConnectTransportError::Network("Listen Together connection closed.".into()))
    }

    pub async fn recv(&mut self) -> Option<TogetherWsEvent> {
        self.inbound.recv().await
    }

    pub fn split(
        self,
    ) -> (
        mpsc::Sender<TogetherMessagePayload>,
        mpsc::Receiver<TogetherWsEvent>,
        watch::Sender<bool>,
    ) {
        (self.outbound, self.inbound, self.shutdown)
    }

    pub fn close(&self) {
        let _ = self.shutdown.send(true);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    use super::*;
    use crate::connect::together_e2e::{
        derive_from_short_room_code, derive_high_entropy_room_key, TogetherSenderRole,
    };

    #[test]
    fn together_relay_host_pinning_rejects_untrusted_relays_and_http() {
        let room = "AbCdEfGhIjKlMnOpQrStUv";
        assert_eq!(
            build_together_ws_url(room, None, false).unwrap(),
            format!("wss://together.seaow.com/room/{room}")
        );
        assert_eq!(
            build_together_ws_url(room, Some("wss://together.seaow.com/"), false).unwrap(),
            format!("wss://together.seaow.com/room/{room}")
        );
        for bad in [
            "ws://together.seaow.com",
            "wss://evil.example.com",
            "wss://together.seaow.com.evil.com",
            "ws://127.0.0.1:8080",
        ] {
            assert!(
                matches!(
                    build_together_ws_url(room, Some(bad), false),
                    Err(ConnectTransportError::Crypto(
                        TogetherCryptoError::InvalidRelayOrigin(_)
                    ))
                ),
                "{bad}"
            );
        }
        assert!(build_together_ws_url("short", None, false).is_err());
        assert_eq!(
            build_together_ws_url(room, Some("ws://127.0.0.1:9090"), true).unwrap(),
            format!("ws://127.0.0.1:9090/room/{room}")
        );
    }

    #[tokio::test]
    async fn together_transport_shared_session_seals_opens_and_rejects_replay_and_tampering() {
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

        let derived = derive_from_short_room_code("BN2G-XFRUN", None, false).unwrap();
        let key =
            derive_high_entropy_room_key(&derived.room_key.to_base64url(), &derived.room_id)
                .unwrap();
        let leader = Arc::new(Mutex::new(
            TogetherRoomSession::new(
                derived.room_id.clone(),
                key.clone(),
                "leader_1".into(),
                TogetherSenderRole::Leader,
            )
            .unwrap(),
        ));
        let peer = Arc::new(Mutex::new(
            TogetherRoomSession::new(
                derived.room_id,
                key,
                "peer_2".into(),
                TogetherSenderRole::Peer,
            )
            .unwrap(),
        ));

        let relay = format!("ws://127.0.0.1:{port}");
        let mut t_leader =
            TogetherTransport::connect_shared_with_relay(Arc::clone(&leader), Some(&relay), true)
                .unwrap();
        let mut t_peer =
            TogetherTransport::connect_shared_with_relay(Arc::clone(&peer), Some(&relay), true)
                .unwrap();
        assert_eq!(t_leader.recv().await, Some(TogetherWsEvent::Connected));
        assert_eq!(t_peer.recv().await, Some(TogetherWsEvent::Connected));

        t_leader
            .send(TogetherMessagePayload::Transport {
                playing: true,
                position: 42.5,
            })
            .await
            .unwrap();
        match t_peer.recv().await {
            Some(TogetherWsEvent::Message(m)) => {
                assert_eq!((m.from.as_str(), m.seq), ("leader_1", 1));
                assert_eq!(
                    m.payload,
                    TogetherMessagePayload::Transport {
                        playing: true,
                        position: 42.5
                    }
                );
            }
            other => panic!("expected authentic decrypted message, got {other:?}"),
        }
        assert_eq!(leader.lock().unwrap().outgoing_seq(), 1);
        assert!(peer.lock().unwrap().snapshot().playing);
        assert!((peer.lock().unwrap().snapshot().position - 42.5).abs() < 1e-6);
        assert!(matches!(
            t_peer.recv().await,
            Some(TogetherWsEvent::RejectedFrame(
                TogetherCryptoError::InvalidSequence { seq: 1, .. }
            ))
        ));
        assert!(matches!(
            t_peer.recv().await,
            Some(TogetherWsEvent::RejectedFrame(
                TogetherCryptoError::AuthenticationFailed
            ))
        ));
        t_leader.close();
        t_peer.close();
        let _ = server.await;
    }
}
