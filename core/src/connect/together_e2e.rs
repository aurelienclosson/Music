//! End-to-end `AES-256-GCM` room encryption, room-bound AAD framing, and strictly monotonic
//! `ReplayWindow` (`seq: u64`) anti-replay protection for Seaow Music Listen Together.
//!
//! Re-exports [`super::together_keys`] so callers importing `seaowcore::connect::together_e2e::*`
//! access key derivation (`HKDF-SHA256` + 210,000-iteration `PBKDF2-HMAC-SHA256`), AEAD framing,
//! and anti-replay session state from a single boundary while keeping every file `<= 700` lines.

use std::collections::{HashMap, VecDeque};

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Key, Nonce,
};
use serde::{Deserialize, Serialize};

pub use super::together_keys::{
    decode_base64url, derive_from_short_room_code, derive_high_entropy_room_key,
    derive_room_key_hkdf, encode_base64url, generate_random_token, generate_short_room_code,
    is_valid_member_id, is_valid_room_id, normalize_short_room_code, resolve_allowed_relay,
    DerivedShortCodeRoom, TogetherRoomKey, TOGETHER_ALLOWED_PROD_HOST, TOGETHER_PBKDF2_ITERATIONS,
    TOGETHER_RELAY_ORIGIN, TOGETHER_URI_SCHEME,
};

/// Wire protocol version bound into every room AAD envelope.
pub const TOGETHER_PROTOCOL_VERSION: u16 = 2;
/// AES-256 key size in bytes (256 bits).
pub const TOGETHER_KEY_LEN: usize = 32;
/// Random room identifier entropy in bytes (128 bits -> 22 base64url characters).
pub const TOGETHER_ROOM_TOKEN_LEN: usize = 16;
/// AES-GCM nonce size in bytes (96 bits).
pub const TOGETHER_NONCE_LEN: usize = 12;
/// AES-GCM authentication tag size in bytes (128 bits).
pub const TOGETHER_TAG_LEN: usize = 16;
/// Relay maximum WebSocket binary payload size (64 KiB).
pub const TOGETHER_MAX_FRAME_BYTES: usize = 64 * 1024;
/// Maximum concurrent peer senders tracked per room anti-replay window.
pub const TOGETHER_MAX_TRACKED_SENDERS: usize = 64;
/// Maximum upcoming tracks shared in a Listen Together queue window.
pub const TOGETHER_QUEUE_LIMIT: usize = 100;
/// Maximum preceding tracks retained ahead of the active track in a shared queue window.
pub const TOGETHER_QUEUE_BEHIND: usize = 10;

const WIRE_MAGIC: [u8; 4] = *b"STG2";

/// Errors returned by Listen Together E2E key derivation, framing, AEAD, and anti-replay checks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TogetherCryptoError {
    #[error("invalid room identifier: {0}")]
    InvalidRoomId(String),
    #[error("invalid sender identifier: {0}")]
    InvalidSenderId(String),
    #[error("invalid short room code (expected 9 alphanumeric characters)")]
    InvalidRoomCode,
    #[error("disallowed Listen Together relay host: {0}")]
    InvalidRelayOrigin(String),
    #[error("invalid room key material: {0}")]
    InvalidKeyMaterial(&'static str),
    #[error("replay or non-monotonic sequence rejected for '{sender_id}': seq={seq}, last={last_seen:?}")]
    InvalidSequence {
        sender_id: String,
        seq: u64,
        last_seen: Option<u64>,
    },
    #[error("malformed Listen Together wire envelope: {0}")]
    MalformedEnvelope(&'static str),
    #[error("envelope size {len} exceeds relay ceiling {max}")]
    FrameTooLarge { len: usize, max: usize },
    #[error("AES-256-GCM authentication failed (tampered ciphertext, tag, or room AAD)")]
    AuthenticationFailed,
    #[error("invalid decrypted Listen Together message payload: {0}")]
    InvalidPayload(String),
    #[error("operating system CSPRNG unavailable")]
    RngFailure,
}

/// Sender role bound into Listen Together room AAD to prevent privilege spoofing across frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TogetherSenderRole {
    Leader,
    Peer,
}

impl TogetherSenderRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Leader => "leader",
            Self::Peer => "peer",
        }
    }

    const fn to_wire_byte(self) -> u8 {
        match self {
            Self::Leader => 1,
            Self::Peer => 2,
        }
    }

    const fn from_wire_byte(byte: u8) -> Result<Self, TogetherCryptoError> {
        match byte {
            1 => Ok(Self::Leader),
            2 => Ok(Self::Peer),
            _ => Err(TogetherCryptoError::MalformedEnvelope("unknown sender role byte")),
        }
    }
}

/// Room-bound Additional Authenticated Data (AAD) cryptographically tying every `AES-256-GCM`
/// envelope to its target `room_id`, `protocol_version`, `sender_role`, `sender_id`, and `seq`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TogetherAad {
    pub room_id: String,
    pub protocol_version: u16,
    pub sender_role: TogetherSenderRole,
    pub sender_id: String,
    pub seq: u64,
}

impl TogetherAad {
    pub fn to_canonical_bytes(&self) -> Result<Vec<u8>, TogetherCryptoError> {
        if !is_valid_room_id(&self.room_id) {
            return Err(TogetherCryptoError::InvalidRoomId(self.room_id.clone()));
        }
        if !is_valid_member_id(&self.sender_id) {
            return Err(TogetherCryptoError::InvalidSenderId(self.sender_id.clone()));
        }
        if self.protocol_version != TOGETHER_PROTOCOL_VERSION {
            return Err(TogetherCryptoError::AuthenticationFailed);
        }
        if self.seq == 0 {
            return Err(TogetherCryptoError::InvalidSequence {
                sender_id: self.sender_id.clone(),
                seq: 0,
                last_seen: None,
            });
        }
        Ok(format!(
            "seaow-together:v{}:{}:{}:{}:{}",
            self.protocol_version,
            self.room_id,
            self.sender_role.as_str(),
            self.sender_id,
            self.seq
        )
        .into_bytes())
    }
}

/// Authenticated `AES-256-GCM` Listen Together envelope (`nonce` 96-bit + `ciphertext` + 16-byte `auth_tag`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TogetherEnvelope {
    pub protocol_version: u16,
    pub sender_role: TogetherSenderRole,
    pub sender_id: String,
    pub seq: u64,
    pub nonce: [u8; TOGETHER_NONCE_LEN],
    pub ciphertext: Vec<u8>,
    pub auth_tag: [u8; TOGETHER_TAG_LEN],
}

impl TogetherEnvelope {
    /// Serializes the envelope into a compact binary WebSocket frame (`<= 64 KiB`).
    pub fn to_wire_bytes(&self) -> Result<Vec<u8>, TogetherCryptoError> {
        if !is_valid_member_id(&self.sender_id) {
            return Err(TogetherCryptoError::InvalidSenderId(self.sender_id.clone()));
        }
        let sender_bytes = self.sender_id.as_bytes();
        let sender_len = u8::try_from(sender_bytes.len())
            .map_err(|_| TogetherCryptoError::InvalidSenderId(self.sender_id.clone()))?;
        let total_len =
            16 + sender_bytes.len() + TOGETHER_NONCE_LEN + self.ciphertext.len() + TOGETHER_TAG_LEN;
        if total_len > TOGETHER_MAX_FRAME_BYTES {
            return Err(TogetherCryptoError::FrameTooLarge {
                len: total_len,
                max: TOGETHER_MAX_FRAME_BYTES,
            });
        }
        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(&WIRE_MAGIC);
        out.extend_from_slice(&self.protocol_version.to_be_bytes());
        out.push(self.sender_role.to_wire_byte());
        out.push(sender_len);
        out.extend_from_slice(sender_bytes);
        out.extend_from_slice(&self.seq.to_be_bytes());
        out.extend_from_slice(&self.nonce);
        out.extend_from_slice(&self.ciphertext);
        out.extend_from_slice(&self.auth_tag);
        Ok(out)
    }

    /// Parses a binary WebSocket frame back into a [`TogetherEnvelope`].
    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, TogetherCryptoError> {
        if bytes.len() > TOGETHER_MAX_FRAME_BYTES {
            return Err(TogetherCryptoError::FrameTooLarge {
                len: bytes.len(),
                max: TOGETHER_MAX_FRAME_BYTES,
            });
        }
        if bytes.len() < 45 {
            return Err(TogetherCryptoError::MalformedEnvelope("frame shorter than minimum header"));
        }
        if bytes[..4] != WIRE_MAGIC {
            return Err(TogetherCryptoError::MalformedEnvelope("invalid frame magic"));
        }
        let protocol_version = u16::from_be_bytes([bytes[4], bytes[5]]);
        let sender_role = TogetherSenderRole::from_wire_byte(bytes[6])?;
        let sender_len = usize::from(bytes[7]);
        if sender_len == 0 || sender_len > 64 {
            return Err(TogetherCryptoError::MalformedEnvelope("invalid sender ID length"));
        }
        if bytes.len() < 8 + sender_len + 8 + TOGETHER_NONCE_LEN + TOGETHER_TAG_LEN {
            return Err(TogetherCryptoError::MalformedEnvelope("truncated envelope body"));
        }
        let sender_str = std::str::from_utf8(&bytes[8..8 + sender_len])
            .map_err(|_| TogetherCryptoError::MalformedEnvelope("non-UTF8 sender ID"))?;
        if !is_valid_member_id(sender_str) {
            return Err(TogetherCryptoError::InvalidSenderId(sender_str.to_owned()));
        }
        let seq_off = 8 + sender_len;
        let seq = u64::from_be_bytes(bytes[seq_off..seq_off + 8].try_into().unwrap());
        let nonce_off = seq_off + 8;
        let nonce: [u8; TOGETHER_NONCE_LEN] = bytes
            [nonce_off..nonce_off + TOGETHER_NONCE_LEN]
            .try_into()
            .unwrap();
        let ct_off = nonce_off + TOGETHER_NONCE_LEN;
        let tag_off = bytes.len() - TOGETHER_TAG_LEN;
        let ciphertext = bytes[ct_off..tag_off].to_vec();
        let auth_tag: [u8; TOGETHER_TAG_LEN] = bytes[tag_off..].try_into().unwrap();
        Ok(Self {
            protocol_version,
            sender_role,
            sender_id: sender_str.to_owned(),
            seq,
            nonce,
            ciphertext,
            auth_tag,
        })
    }
}

/// Encrypts `plaintext` with `AES-256-GCM` using a fresh 96-bit CSPRNG nonce and room-bound AAD.
pub fn seal_envelope(
    key: &TogetherRoomKey,
    aad: &TogetherAad,
    plaintext: &[u8],
) -> Result<TogetherEnvelope, TogetherCryptoError> {
    let aad_bytes = aad.to_canonical_bytes()?;
    let mut nonce_bytes = [0u8; TOGETHER_NONCE_LEN];
    getrandom::fill(&mut nonce_bytes).map_err(|_| TogetherCryptoError::RngFailure)?;
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key.as_bytes()));
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: plaintext,
                aad: &aad_bytes,
            },
        )
        .map_err(|_| TogetherCryptoError::AuthenticationFailed)?;
    let tag_start = sealed.len() - TOGETHER_TAG_LEN;
    let ciphertext = sealed[..tag_start].to_vec();
    let auth_tag: [u8; TOGETHER_TAG_LEN] = sealed[tag_start..].try_into().unwrap();
    let total = 16 + aad.sender_id.len() + TOGETHER_NONCE_LEN + ciphertext.len() + TOGETHER_TAG_LEN;
    if total > TOGETHER_MAX_FRAME_BYTES {
        return Err(TogetherCryptoError::FrameTooLarge {
            len: total,
            max: TOGETHER_MAX_FRAME_BYTES,
        });
    }
    Ok(TogetherEnvelope {
        protocol_version: aad.protocol_version,
        sender_role: aad.sender_role,
        sender_id: aad.sender_id.clone(),
        seq: aad.seq,
        nonce: nonce_bytes,
        ciphertext,
        auth_tag,
    })
}

/// Verifies room-bound AAD + 16-byte `AES-256-GCM` authentication tag, then enforces and commits
/// monotonic anti-replay tracking in `replay_window`.
pub fn open_envelope(
    key: &TogetherRoomKey,
    expected_room_id: &str,
    envelope: &TogetherEnvelope,
    replay_window: &mut ReplayWindow,
) -> Result<Vec<u8>, TogetherCryptoError> {
    if !is_valid_room_id(expected_room_id) {
        return Err(TogetherCryptoError::InvalidRoomId(expected_room_id.to_owned()));
    }
    if envelope.protocol_version != TOGETHER_PROTOCOL_VERSION
        || !is_valid_member_id(&envelope.sender_id)
    {
        return Err(TogetherCryptoError::AuthenticationFailed);
    }
    if envelope.seq == 0 {
        return Err(TogetherCryptoError::InvalidSequence {
            sender_id: envelope.sender_id.clone(),
            seq: 0,
            last_seen: replay_window.last_seen(&envelope.sender_id),
        });
    }
    let aad = TogetherAad {
        room_id: expected_room_id.to_owned(),
        protocol_version: envelope.protocol_version,
        sender_role: envelope.sender_role,
        sender_id: envelope.sender_id.clone(),
        seq: envelope.seq,
    };
    let aad_bytes = aad
        .to_canonical_bytes()
        .map_err(|_| TogetherCryptoError::AuthenticationFailed)?;
    let mut combined = Vec::with_capacity(envelope.ciphertext.len() + TOGETHER_TAG_LEN);
    combined.extend_from_slice(&envelope.ciphertext);
    combined.extend_from_slice(&envelope.auth_tag);

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key.as_bytes()));
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(&envelope.nonce),
            Payload {
                msg: &combined,
                aad: &aad_bytes,
            },
        )
        .map_err(|_| TogetherCryptoError::AuthenticationFailed)?;

    replay_window.accept(&envelope.sender_id, envelope.seq)?;
    Ok(plaintext)
}

/// Strictly monotonic per-sender anti-replay sequence tracker (`seq: u64 >= 1`).
#[derive(Debug, Clone)]
pub struct ReplayWindow {
    max_senders: usize,
    last_seen_by_sender: HashMap<String, u64>,
    insertion_order: VecDeque<String>,
}

impl Default for ReplayWindow {
    fn default() -> Self {
        Self::new(TOGETHER_MAX_TRACKED_SENDERS)
    }
}

impl ReplayWindow {
    pub fn new(max_senders: usize) -> Self {
        let cap = max_senders.max(1);
        Self {
            max_senders: cap,
            last_seen_by_sender: HashMap::with_capacity(cap.min(64)),
            insertion_order: VecDeque::with_capacity(cap.min(64)),
        }
    }

    pub fn last_seen(&self, sender_id: &str) -> Option<u64> {
        self.last_seen_by_sender.get(sender_id).copied()
    }

    pub fn check(&self, sender_id: &str, seq: u64) -> Result<(), TogetherCryptoError> {
        if !is_valid_member_id(sender_id) {
            return Err(TogetherCryptoError::InvalidSenderId(sender_id.to_owned()));
        }
        let prev = self.last_seen_by_sender.get(sender_id).copied();
        if seq == 0 || prev.is_some_and(|last| seq <= last) {
            return Err(TogetherCryptoError::InvalidSequence {
                sender_id: sender_id.to_owned(),
                seq,
                last_seen: prev,
            });
        }
        Ok(())
    }

    pub fn accept(&mut self, sender_id: &str, seq: u64) -> Result<(), TogetherCryptoError> {
        self.check(sender_id, seq)?;
        if !self.last_seen_by_sender.contains_key(sender_id) {
            if self.last_seen_by_sender.len() >= self.max_senders {
                if let Some(oldest) = self.insertion_order.pop_front() {
                    self.last_seen_by_sender.remove(&oldest);
                }
            }
            self.insertion_order.push_back(sender_id.to_owned());
        }
        self.last_seen_by_sender.insert(sender_id.to_owned(), seq);
        Ok(())
    }

    pub fn remove_sender(&mut self, sender_id: &str) {
        if self.last_seen_by_sender.remove(sender_id).is_some() {
            self.insertion_order.retain(|id| id != sender_id);
        }
    }

    pub fn clear(&mut self) {
        self.last_seen_by_sender.clear();
        self.insertion_order.clear();
    }
}

/// Minimal track payload shared inside Listen Together E2E `queue` sync messages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TogetherTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub hue: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

/// Strongly typed Listen Together inner JSON payload matching `together.ts` (`MessageBody`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum TogetherMessagePayload {
    Hello { name: String },
    Here { name: String },
    Bye,
    Need,
    Queue {
        tracks: Vec<TogetherTrack>,
        index: usize,
        playing: bool,
        position: f64,
    },
    Transport { playing: bool, position: f64 },
    Seek { position: f64 },
    Beat { id: String, playing: bool, position: f64 },
}

/// Authenticated inner Listen Together JSON message carrying sender identity and monotonic `seq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TogetherMessage {
    pub from: String,
    pub seq: u64,
    #[serde(flatten)]
    pub payload: TogetherMessagePayload,
}

/// Stateful E2E room session pairing an outgoing monotonic sequence generator with an incoming
/// [`ReplayWindow`] and room-bound `AES-256-GCM` key.
#[derive(Debug, Clone)]
pub struct TogetherRoomSession {
    room_id: String,
    key: TogetherRoomKey,
    local_sender_id: String,
    local_role: TogetherSenderRole,
    outgoing_seq: u64,
    replay_window: ReplayWindow,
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
        let preview_seq = self
            .outgoing_seq
            .checked_add(1)
            .ok_or(TogetherCryptoError::InvalidKeyMaterial("sequence counter exhausted"))?;
        let msg = TogetherMessage {
            from: self.local_sender_id.clone(),
            seq: preview_seq,
            payload,
        };
        let encoded = serde_json::to_vec(&msg)
            .map_err(|e| TogetherCryptoError::InvalidPayload(e.to_string()))?;
        self.seal_bytes(&encoded)
    }

    pub fn open_message(
        &mut self,
        envelope: &TogetherEnvelope,
    ) -> Result<TogetherMessage, TogetherCryptoError> {
        let plain = self.open_bytes(envelope)?;
        let msg: TogetherMessage = serde_json::from_slice(&plain)
            .map_err(|e| TogetherCryptoError::InvalidPayload(e.to_string()))?;
        if msg.from != envelope.sender_id || msg.seq != envelope.seq {
            return Err(TogetherCryptoError::AuthenticationFailed);
        }
        if matches!(msg.payload, TogetherMessagePayload::Bye) {
            self.replay_window.remove_sender(&msg.from);
        }
        Ok(msg)
    }
}
