//! Deterministic Seaow Connect session state machine (`ConnectSessionState`), active output
//! routing (`Local` vs `Remote`), and monotonic timestamp watermarks preventing stale remote
//! updates from clobbering newer local user actions.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::protocol::{
    is_valid_connect_id, sanitize_device_name, ConnectClientFrame, ConnectProtocolError,
    ConnectServerFrame, DeviceDescriptor, DevicePlatform, PlaybackSnapshot, RemoteTransportCommand,
};

/// Active audio output target tracked by [`ConnectSessionState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActiveOutputTarget {
    #[default]
    Local,
    Remote {
        device_id: String,
        name: String,
    },
}

/// Outcome returned when applying an inbound [`ConnectServerFrame`] to [`ConnectSessionState`].
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectFrameOutcome {
    DevicesSynced {
        active_output: ActiveOutputTarget,
        stale_target_ignored: bool,
    },
    StaleFrameRejected {
        server_time: u64,
        watermark_ms: u64,
    },
    ExecuteCommand {
        from_device_id: String,
        command: RemoteTransportCommand,
    },
    StaleCommandRejected {
        from_device_id: String,
        ts: u64,
        last_local_action_ms: u64,
    },
    Ack {
        command: String,
        delivered: u32,
    },
    Heartbeat {
        ts: u64,
    },
    ServerError {
        error: String,
    },
}

/// Deterministic Seaow Connect session state tracking registered peer devices, active output
/// routing (`Local` vs `Remote`), and monotonic timestamp watermarks so stale network snapshots
/// never overwrite newer local user actions.
#[derive(Debug, Clone)]
pub struct ConnectSessionState {
    local_device_id: String,
    local_device_name: String,
    local_platform: DevicePlatform,
    peers: BTreeMap<String, DeviceDescriptor>,
    active_output: ActiveOutputTarget,
    local_snapshot: Option<PlaybackSnapshot>,
    last_local_action_ms: u64,
    last_server_time_ms: u64,
    peer_snapshot_watermarks_ms: HashMap<String, u64>,
}

impl ConnectSessionState {
    /// Creates a new [`ConnectSessionState`] with a validated `local_device_id` and sanitized
    /// `local_device_name` (`<= 64` chars, zero control characters).
    pub fn new(
        local_device_id: String,
        raw_device_name: &str,
        local_platform: DevicePlatform,
    ) -> Result<Self, ConnectProtocolError> {
        let clean_id = local_device_id.trim().to_owned();
        if !is_valid_connect_id(&clean_id) {
            return Err(ConnectProtocolError::InvalidIdentifier(clean_id));
        }
        let clean_name = sanitize_device_name(raw_device_name);
        if clean_name.is_empty() {
            return Err(ConnectProtocolError::EmptyDeviceName);
        }
        Ok(Self {
            local_device_id: clean_id,
            local_device_name: clean_name,
            local_platform,
            peers: BTreeMap::new(),
            active_output: ActiveOutputTarget::Local,
            local_snapshot: None,
            last_local_action_ms: 0,
            last_server_time_ms: 0,
            peer_snapshot_watermarks_ms: HashMap::new(),
        })
    }

    pub fn local_device_id(&self) -> &str {
        &self.local_device_id
    }

    pub fn local_device_name(&self) -> &str {
        &self.local_device_name
    }

    pub const fn local_platform(&self) -> DevicePlatform {
        self.local_platform
    }

    pub fn active_output(&self) -> &ActiveOutputTarget {
        &self.active_output
    }

    pub fn peers(&self) -> &BTreeMap<String, DeviceDescriptor> {
        &self.peers
    }

    pub fn peer(&self, device_id: &str) -> Option<&DeviceDescriptor> {
        self.peers.get(device_id)
    }

    pub fn local_snapshot(&self) -> Option<&PlaybackSnapshot> {
        self.local_snapshot.as_ref()
    }

    pub const fn last_local_action_ms(&self) -> u64 {
        self.last_local_action_ms
    }

    pub const fn last_server_time_ms(&self) -> u64 {
        self.last_server_time_ms
    }

    /// Updates and sanitizes the local device hostname (`<= 64` chars, zero control chars).
    pub fn rename_local_device(&mut self, raw_name: &str) -> Result<&str, ConnectProtocolError> {
        let clean = sanitize_device_name(raw_name);
        if clean.is_empty() {
            return Err(ConnectProtocolError::EmptyDeviceName);
        }
        self.local_device_name = clean;
        Ok(&self.local_device_name)
    }

    /// Records a local user playback update with a monotonic timestamp watermark and returns the
    /// outbound [`ConnectClientFrame::State`] frame.
    pub fn record_local_action(
        &mut self,
        snapshot: PlaybackSnapshot,
        claim_active: bool,
        action_ts_ms: u64,
    ) -> ConnectClientFrame {
        let effective_ts = action_ts_ms.max(self.last_local_action_ms);
        self.last_local_action_ms = effective_ts;
        let mut clean = snapshot.sanitized();
        clean.updated_at = effective_ts;
        if claim_active || clean.playing {
            self.active_output = ActiveOutputTarget::Local;
        }
        self.local_snapshot = Some(clean.clone());
        ConnectClientFrame::State {
            playback: Some(clean),
            device_name: Some(self.local_device_name.clone()),
            claim_active,
        }
    }

    /// Explicitly switches the active output target back to local playback.
    pub fn switch_output_to_local(&mut self, action_ts_ms: u64) {
        self.last_local_action_ms = action_ts_ms.max(self.last_local_action_ms);
        self.active_output = ActiveOutputTarget::Local;
    }

    /// Explicitly switches the active output target to a registered online peer device.
    pub fn switch_output_to_remote(
        &mut self,
        device_id: &str,
        action_ts_ms: u64,
    ) -> Result<ActiveOutputTarget, ConnectProtocolError> {
        if device_id == self.local_device_id {
            self.switch_output_to_local(action_ts_ms);
            return Ok(ActiveOutputTarget::Local);
        }
        let peer = self
            .peers
            .get(device_id)
            .ok_or_else(|| ConnectProtocolError::UnknownPeer(device_id.to_owned()))?;
        if !peer.online {
            return Err(ConnectProtocolError::PeerOffline(device_id.to_owned()));
        }
        self.last_local_action_ms = action_ts_ms.max(self.last_local_action_ms);
        let target = ActiveOutputTarget::Remote {
            device_id: peer.device_id.clone(),
            name: peer.device_name.clone(),
        };
        self.active_output = target.clone();
        Ok(target)
    }

    /// Builds an outbound remote transport command targeting an online registered peer.
    pub fn build_remote_command(
        &self,
        target_device_id: &str,
        command: RemoteTransportCommand,
    ) -> Result<ConnectClientFrame, ConnectProtocolError> {
        let peer = self
            .peers
            .get(target_device_id)
            .ok_or_else(|| ConnectProtocolError::UnknownPeer(target_device_id.to_owned()))?;
        if !peer.online {
            return Err(ConnectProtocolError::PeerOffline(target_device_id.to_owned()));
        }
        Ok(ConnectClientFrame::Command {
            target_device_id: peer.device_id.clone(),
            command,
        })
    }

    /// Applies an inbound [`ConnectServerFrame`] while rejecting stale server timestamps and stale
    /// peer playback snapshots that predate recent local user actions.
    pub fn apply_server_frame(&mut self, frame: ConnectServerFrame) -> ConnectFrameOutcome {
        match frame {
            ConnectServerFrame::Welcome {
                active_device_id,
                devices,
                server_time,
                ..
            }
            | ConnectServerFrame::DevicesUpdated {
                active_device_id,
                devices,
                server_time,
            } => self.apply_device_roster(active_device_id, devices, server_time),
            ConnectServerFrame::Command {
                from_device_id,
                command,
                ts,
            } => {
                if matches!(command, RemoteTransportCommand::Pause { superseded: true })
                    && ts < self.last_local_action_ms
                {
                    return ConnectFrameOutcome::StaleCommandRejected {
                        from_device_id,
                        ts,
                        last_local_action_ms: self.last_local_action_ms,
                    };
                }
                if matches!(
                    command,
                    RemoteTransportCommand::Play
                        | RemoteTransportCommand::TransferHere { .. }
                        | RemoteTransportCommand::Activate
                ) {
                    self.active_output = ActiveOutputTarget::Local;
                    self.last_local_action_ms = self.last_local_action_ms.max(ts);
                }
                ConnectFrameOutcome::ExecuteCommand {
                    from_device_id,
                    command,
                }
            }
            ConnectServerFrame::CommandAck {
                command, delivered, ..
            } => ConnectFrameOutcome::Ack { command, delivered },
            ConnectServerFrame::Pong { ts } => ConnectFrameOutcome::Heartbeat { ts },
            ConnectServerFrame::Error { error } => ConnectFrameOutcome::ServerError { error },
        }
    }

    fn apply_device_roster(
        &mut self,
        active_device_id: Option<String>,
        devices: Vec<DeviceDescriptor>,
        server_time: u64,
    ) -> ConnectFrameOutcome {
        if server_time < self.last_server_time_ms {
            return ConnectFrameOutcome::StaleFrameRejected {
                server_time,
                watermark_ms: self.last_server_time_ms,
            };
        }
        self.last_server_time_ms = server_time;

        let mut next_peers = BTreeMap::new();
        for raw_dev in devices {
            let Ok(mut dev) = raw_dev.sanitized() else {
                continue;
            };
            if dev.device_id == self.local_device_id {
                continue;
            }
            if let Some(ref incoming_pb) = dev.playback {
                let prev_watermark = self
                    .peer_snapshot_watermarks_ms
                    .get(&dev.device_id)
                    .copied()
                    .unwrap_or(0);
                if incoming_pb.updated_at < prev_watermark {
                    if let Some(prev_peer) = self.peers.get(&dev.device_id) {
                        dev.playback = prev_peer.playback.clone();
                    }
                } else {
                    self.peer_snapshot_watermarks_ms
                        .insert(dev.device_id.clone(), incoming_pb.updated_at);
                }
            } else if !dev.online {
                self.peer_snapshot_watermarks_ms.remove(&dev.device_id);
            }
            next_peers.insert(dev.device_id.clone(), dev);
        }
        self.peers = next_peers;

        if let ActiveOutputTarget::Remote { ref device_id, .. } = self.active_output {
            match self.peers.get(device_id) {
                Some(peer) if peer.online => {
                    self.active_output = ActiveOutputTarget::Remote {
                        device_id: peer.device_id.clone(),
                        name: peer.device_name.clone(),
                    };
                }
                _ => {
                    self.active_output = ActiveOutputTarget::Local;
                }
            }
        }

        let mut stale_target_ignored = false;
        if server_time < self.last_local_action_ms {
            stale_target_ignored = true;
        } else {
            match active_device_id {
                Some(ref active_id) if active_id == &self.local_device_id => {
                    self.active_output = ActiveOutputTarget::Local;
                }
                Some(ref active_id) => {
                    if let Some(peer) = self.peers.get(active_id).filter(|p| p.online) {
                        let peer_ts = peer
                            .playback
                            .as_ref()
                            .map(|pb| pb.updated_at)
                            .unwrap_or(server_time);
                        if peer_ts < self.last_local_action_ms {
                            stale_target_ignored = true;
                        } else {
                            self.active_output = ActiveOutputTarget::Remote {
                                device_id: peer.device_id.clone(),
                                name: peer.device_name.clone(),
                            };
                        }
                    }
                }
                None => {}
            }
        }

        ConnectFrameOutcome::DevicesSynced {
            active_output: self.active_output.clone(),
            stale_target_ignored,
        }
    }
}
