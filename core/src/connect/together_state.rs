//! Listen Together room message payloads (`Hello`, `Here`, `Bye`, `Need`, `Queue`, `Track`,
//! `Transport`, `Seek`, `Beat`), queue-window sanitization, and stateful [`TogetherRoomSession`]
//! with synchronized [`TogetherRoomSnapshot`] tracking and leader-only playback authorization.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::catalog::model::Entry;
use crate::offline::seao::is_allowed_cover_url;

use super::together_e2e::{
    open_envelope, seal_envelope, ReplayWindow, TogetherAad, TogetherCryptoError, TogetherEnvelope,
    TogetherSenderRole, TOGETHER_MAX_TRACKED_SENDERS, TOGETHER_PROTOCOL_VERSION,
    TOGETHER_QUEUE_BEHIND, TOGETHER_QUEUE_LIMIT,
};
use super::together_keys::{is_valid_member_id, is_valid_room_id, TogetherRoomKey};

const MAX_TOGETHER_TEXT_CHARS: usize = 300;
const MAX_TOGETHER_PEER_NAME_CHARS: usize = 64;
const MAX_TOGETHER_DURATION_SECS: f64 = 86_400.0;

fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}'
    )
}

fn clean_text(raw: &str, max_chars: usize) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_control(*c))
        .collect();
    let bounded: String = cleaned.trim().chars().take(max_chars).collect();
    bounded.trim().to_owned()
}

fn is_valid_track_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn sanitize_optional_catalog_id(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_owned()).filter(|s| {
        (1..=128).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

fn sanitize_position(raw: f64) -> f64 {
    if raw.is_finite() && raw >= 0.0 {
        raw.min(MAX_TOGETHER_DURATION_SECS)
    } else {
        0.0
    }
}

/// Track metadata shared inside Listen Together `queue` and `track` synchronization frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TogetherTrack {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub album: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub hue: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub explicit: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_video_clip: bool,
}

impl TogetherTrack {
    /// Converts a catalog [`Entry`] into a [`TogetherTrack`].
    pub fn from_entry(entry: &Entry) -> Self {
        Self {
            id: entry.id.clone(),
            title: entry.title.clone(),
            artist: entry.artist.clone(),
            artist_id: entry.artist_id.clone(),
            album: entry.album.clone(),
            album_id: entry.album_id.clone(),
            duration: f64::from(entry.duration),
            hue: 0,
            cover: entry.cover.clone(),
            explicit: entry.explicit,
            has_video_clip: entry.has_video_clip,
        }
    }

    /// Validates identifiers, strips control/bidi characters, bounds durations, and enforces
    /// `https://` artwork host allowlists.
    pub fn sanitized(self) -> Option<Self> {
        let id = self.id.trim().to_owned();
        if !is_valid_track_id(&id) {
            return None;
        }
        let mut title = clean_text(&self.title, MAX_TOGETHER_TEXT_CHARS);
        if title.is_empty() {
            title.clone_from(&id);
        }
        let artist = clean_text(&self.artist, MAX_TOGETHER_TEXT_CHARS);
        let album = clean_text(&self.album, MAX_TOGETHER_TEXT_CHARS);
        let duration = sanitize_position(self.duration);
        let cover = self
            .cover
            .map(|c| c.trim().to_owned())
            .filter(|c| is_allowed_cover_url(c));
        Some(Self {
            id,
            title,
            artist,
            artist_id: sanitize_optional_catalog_id(self.artist_id),
            album,
            album_id: sanitize_optional_catalog_id(self.album_id),
            duration,
            hue: self.hue % 360,
            cover,
            explicit: self.explicit,
            has_video_clip: self.has_video_clip,
        })
    }
}

/// Builds a sanitized, bounded (`<= 100` tracks, retaining up to `10` preceding tracks) queue
/// window and remapped active index guaranteed to fit inside the 64 KiB relay frame ceiling.
pub fn build_together_queue_window(
    tracks: &[TogetherTrack],
    active_index: usize,
) -> Option<(Vec<TogetherTrack>, usize)> {
    if tracks.is_empty() {
        return None;
    }
    let clamped_orig = active_index.min(tracks.len() - 1);
    let mut clean: Vec<(usize, TogetherTrack)> = Vec::with_capacity(tracks.len().min(128));
    for (idx, tr) in tracks.iter().enumerate() {
        if let Some(sanitized) = tr.clone().sanitized() {
            clean.push((idx, sanitized));
        }
    }
    if clean.is_empty() {
        return None;
    }
    let clean_active = clean
        .iter()
        .position(|(orig_idx, _)| *orig_idx >= clamped_orig)
        .unwrap_or(clean.len() - 1);
    let start = clean_active.saturating_sub(TOGETHER_QUEUE_BEHIND);
    let end = (start + TOGETHER_QUEUE_LIMIT).min(clean.len());
    let window: Vec<TogetherTrack> = clean[start..end].iter().map(|(_, t)| t.clone()).collect();
    let window_index = clean_active - start;
    Some((window, window_index))
}

/// Strongly typed Listen Together inner JSON payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum TogetherMessagePayload {
    Hello {
        name: String,
    },
    Here {
        name: String,
    },
    Bye,
    Need,
    Queue {
        tracks: Vec<TogetherTrack>,
        index: usize,
        #[serde(default)]
        playing: bool,
        #[serde(default)]
        position: f64,
    },
    Track {
        track: TogetherTrack,
        #[serde(default)]
        playing: bool,
        #[serde(default)]
        position: f64,
    },
    Transport {
        playing: bool,
        position: f64,
    },
    Seek {
        position: f64,
    },
    Beat {
        id: String,
        playing: bool,
        position: f64,
    },
}

impl TogetherMessagePayload {
    /// Returns `true` when the message mutates room playback state and is restricted to `Leader`.
    pub const fn requires_leader(&self) -> bool {
        matches!(
            self,
            Self::Queue { .. }
                | Self::Track { .. }
                | Self::Transport { .. }
                | Self::Seek { .. }
                | Self::Beat { .. }
        )
    }
}

/// Authenticated inner Listen Together JSON message carrying sender identity and monotonic `seq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TogetherMessage {
    pub from: String,
    pub seq: u64,
    #[serde(flatten)]
    pub payload: TogetherMessagePayload,
}

/// Synchronized room playback and member snapshot maintained by [`TogetherRoomSession`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TogetherRoomSnapshot {
    pub peers: BTreeMap<String, String>,
    pub queue: Vec<TogetherTrack>,
    pub current_index: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_track: Option<TogetherTrack>,
    pub playing: bool,
    pub position: f64,
}

/// Stateful room session pairing an outgoing monotonic sequence generator with an incoming
/// [`ReplayWindow`], room-bound `AES-256-GCM` key, and live [`TogetherRoomSnapshot`].
#[derive(Debug, Clone)]
pub struct TogetherRoomSession {
    room_id: String,
    key: TogetherRoomKey,
    local_sender_id: String,
    local_role: TogetherSenderRole,
    outgoing_seq: u64,
    replay_window: ReplayWindow,
    snapshot: TogetherRoomSnapshot,
}

impl TogetherRoomSession {
    pub fn new(
        room_id: String,
        key: TogetherRoomKey,
        local_sender_id: String,
        local_role: TogetherSenderRole,
    ) -> Result<Self, TogetherCryptoError> {
        if !is_valid_room_id(&room_id) {
            return Err(TogetherCryptoError::InvalidRoomId(room_id));
        }
        if !is_valid_member_id(&local_sender_id) {
            return Err(TogetherCryptoError::InvalidSenderId(local_sender_id));
        }
        Ok(Self {
            room_id,
            key,
            local_sender_id,
            local_role,
            outgoing_seq: 0,
            replay_window: ReplayWindow::default(),
            snapshot: TogetherRoomSnapshot::default(),
        })
    }

    pub fn room_id(&self) -> &str {
        &self.room_id
    }

    pub fn local_sender_id(&self) -> &str {
        &self.local_sender_id
    }

    pub const fn local_role(&self) -> TogetherSenderRole {
        self.local_role
    }

    pub fn set_local_role(&mut self, role: TogetherSenderRole) {
        self.local_role = role;
    }

    pub const fn outgoing_seq(&self) -> u64 {
        self.outgoing_seq
    }

    pub const fn snapshot(&self) -> &TogetherRoomSnapshot {
        &self.snapshot
    }

    pub fn seal_bytes(&mut self, plaintext: &[u8]) -> Result<TogetherEnvelope, TogetherCryptoError> {
        let next_seq = self
            .outgoing_seq
            .checked_add(1)
            .ok_or(TogetherCryptoError::InvalidKeyMaterial("sequence counter exhausted"))?;
        let aad = TogetherAad {
            room_id: self.room_id.clone(),
            protocol_version: TOGETHER_PROTOCOL_VERSION,
            sender_role: self.local_role,
            sender_id: self.local_sender_id.clone(),
            seq: next_seq,
        };
        let env = seal_envelope(&self.key, &aad, plaintext)?;
        self.outgoing_seq = next_seq;
        Ok(env)
    }

    pub fn open_bytes(&mut self, envelope: &TogetherEnvelope) -> Result<Vec<u8>, TogetherCryptoError> {
        open_envelope(&self.key, &self.room_id, envelope, &mut self.replay_window)
    }

    pub fn seal_message(
        &mut self,
        payload: TogetherMessagePayload,
    ) -> Result<TogetherEnvelope, TogetherCryptoError> {
        let normalized_payload = match payload {
            TogetherMessagePayload::Queue {
                tracks,
                index,
                playing,
                position,
            } => {
                let (win, win_idx) = build_together_queue_window(&tracks, index)
                    .unwrap_or_else(|| (Vec::new(), 0));
                TogetherMessagePayload::Queue {
                    tracks: win,
                    index: win_idx,
                    playing,
                    position: sanitize_position(position),
                }
            }
            TogetherMessagePayload::Track {
                track,
                playing,
                position,
            } => {
                let clean = track.sanitized().ok_or_else(|| {
                    TogetherCryptoError::InvalidPayload("Unable to share this track.".into())
                })?;
                TogetherMessagePayload::Track {
                    track: clean,
                    playing,
                    position: sanitize_position(position),
                }
            }
            other => other,
        };
        let preview_seq = self
            .outgoing_seq
            .checked_add(1)
            .ok_or(TogetherCryptoError::InvalidKeyMaterial("sequence counter exhausted"))?;
        let msg = TogetherMessage {
            from: self.local_sender_id.clone(),
            seq: preview_seq,
            payload: normalized_payload,
        };
        let encoded = serde_json::to_vec(&msg)
            .map_err(|_| TogetherCryptoError::InvalidPayload("Unable to prepare room update.".into()))?;
        let env = self.seal_bytes(&encoded)?;
        if self.local_role == TogetherSenderRole::Leader || !msg.payload.requires_leader() {
            let sender = self.local_sender_id.clone();
            self.apply_to_snapshot(&sender, &msg.payload);
        }
        Ok(env)
    }

    pub fn open_message(
        &mut self,
        envelope: &TogetherEnvelope,
    ) -> Result<TogetherMessage, TogetherCryptoError> {
        let plain = self.open_bytes(envelope)?;
        let msg: TogetherMessage = serde_json::from_slice(&plain)
            .map_err(|_| TogetherCryptoError::InvalidPayload("Unable to read room update.".into()))?;
        if msg.from != envelope.sender_id || msg.seq != envelope.seq {
            return Err(TogetherCryptoError::AuthenticationFailed);
        }
        if msg.payload.requires_leader() && envelope.sender_role != TogetherSenderRole::Leader {
            return Err(TogetherCryptoError::InvalidPayload(
                "Only the room host can control playback.".into(),
            ));
        }
        if matches!(msg.payload, TogetherMessagePayload::Bye) {
            self.replay_window.remove_sender(&msg.from);
        }
        self.apply_to_snapshot(&msg.from, &msg.payload);
        Ok(msg)
    }

    fn apply_to_snapshot(&mut self, sender_id: &str, payload: &TogetherMessagePayload) {
        match payload {
            TogetherMessagePayload::Hello { name } | TogetherMessagePayload::Here { name } => {
                if self.snapshot.peers.len() < TOGETHER_MAX_TRACKED_SENDERS
                    || self.snapshot.peers.contains_key(sender_id)
                {
                    let mut clean = clean_text(name, MAX_TOGETHER_PEER_NAME_CHARS);
                    if clean.is_empty() {
                        clean = sender_id.to_owned();
                    }
                    self.snapshot.peers.insert(sender_id.to_owned(), clean);
                }
            }
            TogetherMessagePayload::Bye => {
                self.snapshot.peers.remove(sender_id);
            }
            TogetherMessagePayload::Need => {}
            TogetherMessagePayload::Queue {
                tracks,
                index,
                playing,
                position,
            } => {
                if let Some((win, idx)) = build_together_queue_window(tracks, *index) {
                    self.snapshot.current_track = win.get(idx).cloned();
                    self.snapshot.queue = win;
                    self.snapshot.current_index = idx;
                } else {
                    self.snapshot.queue.clear();
                    self.snapshot.current_index = 0;
                    self.snapshot.current_track = None;
                }
                self.snapshot.playing = *playing;
                self.snapshot.position = sanitize_position(*position);
            }
            TogetherMessagePayload::Track {
                track,
                playing,
                position,
            } => {
                if let Some(clean) = track.clone().sanitized() {
                    if let Some(idx) = self.snapshot.queue.iter().position(|t| t.id == clean.id) {
                        self.snapshot.current_index = idx;
                        self.snapshot.queue[idx] = clean.clone();
                    }
                    self.snapshot.current_track = Some(clean);
                    self.snapshot.playing = *playing;
                    self.snapshot.position = sanitize_position(*position);
                }
            }
            TogetherMessagePayload::Transport { playing, position } => {
                self.snapshot.playing = *playing;
                self.snapshot.position = sanitize_position(*position);
            }
            TogetherMessagePayload::Seek { position } => {
                self.snapshot.position = sanitize_position(*position);
            }
            TogetherMessagePayload::Beat {
                id,
                playing,
                position,
            } => {
                if self
                    .snapshot
                    .current_track
                    .as_ref()
                    .is_none_or(|t| t.id == *id)
                {
                    self.snapshot.playing = *playing;
                    self.snapshot.position = sanitize_position(*position);
                }
            }
        }
    }
}
