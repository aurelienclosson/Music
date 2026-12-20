//! Key derivation (`HKDF-SHA256` and `PBKDF2-HMAC-SHA256` 210,000 iterations), unpadded
//! base64url encoding, `GF(32)`-checksummed `XXXX-XXXXX` short invite codes, and relay host
//! pinning for Listen Together.

use std::fmt;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hkdf::Hkdf;
use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;

use super::together_e2e::{
    TogetherCryptoError, TOGETHER_KEY_LEN, TOGETHER_PROTOCOL_VERSION, TOGETHER_ROOM_TOKEN_LEN,
};

/// Production Listen Together WebSocket relay origin.
pub const TOGETHER_RELAY_ORIGIN: &str = "wss://together.seaow.com";
/// Pinned production hostname for Listen Together relay invitations.
pub const TOGETHER_ALLOWED_PROD_HOST: &str = "together.seaow.com";
/// Deep-link scheme for Listen Together invitations.
pub const TOGETHER_URI_SCHEME: &str = "seaow-listen://";
/// Mandatory OWASP PBKDF2-HMAC-SHA256 iteration count for short human room codes.
pub const TOGETHER_PBKDF2_ITERATIONS: u32 = 210_000;

const CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Distinct non-zero, non-unity `GF(32)` generator powers `g^1..g^8` under `x^5 + x^2 + 1` (`0x25`).
/// Guarantees 100% detection of single-character substitutions and two-character transpositions.
const SHORT_CODE_GF32_WEIGHTS: [u8; 8] = [2, 4, 8, 16, 5, 10, 20, 13];
const HKDF_ROOM_KEY_INFO: &[u8] = b"seaow-music-together-aes256gcm-room-key-v2";

const fn gf32_mul(mut a: u8, mut b: u8) -> u8 {
    a &= 0x1F;
    b &= 0x1F;
    let mut product = 0u8;
    let mut i = 0;
    while i < 5 {
        if (b & 1) != 0 {
            product ^= a;
        }
        let carry = (a & 0x10) != 0;
        a = (a << 1) & 0x1F;
        if carry {
            a ^= 0x05;
        }
        b >>= 1;
        i += 1;
    }
    product & 0x1F
}

const fn compute_short_code_checksum(indices: &[u8; 8]) -> u8 {
    let mut acc = 0u8;
    let mut i = 0;
    while i < 8 {
        acc ^= gf32_mul(SHORT_CODE_GF32_WEIGHTS[i], indices[i]);
        i += 1;
    }
    acc & 0x1F
}

fn alphabet_index(byte: u8) -> Option<u8> {
    CODE_ALPHABET
        .iter()
        .position(|&c| c == byte)
        .map(|idx| idx as u8)
}

fn split_invite_relay_and_code(raw: &str) -> Result<(Option<&str>, &str), TogetherCryptoError> {
    let trimmed = raw.trim();
    if trimmed.len() >= TOGETHER_URI_SCHEME.len()
        && trimmed[..TOGETHER_URI_SCHEME.len()].eq_ignore_ascii_case(TOGETHER_URI_SCHEME)
    {
        let rest = &trimmed[TOGETHER_URI_SCHEME.len()..];
        let Some((host, tail)) = rest.split_once('/') else {
            return Err(TogetherCryptoError::InvalidRoomCode);
        };
        let host = host.trim();
        if host.is_empty() {
            return Err(TogetherCryptoError::InvalidRelayOrigin(trimmed.to_owned()));
        }
        let code_part = tail
            .split(['?', '#'])
            .next()
            .unwrap_or(tail)
            .trim_matches('/');
        Ok((Some(host), code_part))
    } else {
        Ok((None, trimmed))
    }
}

fn normalize_code_part(raw_code_part: &str) -> Result<String, TogetherCryptoError> {
    let cleaned: Vec<u8> = raw_code_part
        .trim()
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'-')
        .map(|b| b.to_ascii_uppercase())
        .collect();
    if cleaned.len() != 9 {
        return Err(TogetherCryptoError::InvalidRoomCode);
    }
    let mut indices = [0u8; 9];
    for (slot, &b) in indices.iter_mut().zip(cleaned.iter()) {
        *slot = alphabet_index(b).ok_or(TogetherCryptoError::InvalidRoomCode)?;
    }
    let prefix: [u8; 8] = indices[..8].try_into().unwrap();
    if indices[8] != compute_short_code_checksum(&prefix) {
        return Err(TogetherCryptoError::InvalidRoomCode);
    }
    let mut canonical = String::with_capacity(10);
    for (idx, b) in cleaned.into_iter().enumerate() {
        if idx == 4 {
            canonical.push('-');
        }
        canonical.push(char::from(b));
    }
    Ok(canonical)
}

/// Encodes raw bytes as RFC 4648 URL-safe Base64 with zero `=` padding.
pub fn encode_base64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Decodes an unpadded RFC 4648 URL-safe Base64 string, rejecting padding or non-alphabet bytes.
pub fn decode_base64url(raw: &str) -> Result<Vec<u8>, TogetherCryptoError> {
    if raw.is_empty()
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(TogetherCryptoError::InvalidKeyMaterial(
            "invalid unpadded base64url encoding",
        ));
    }
    URL_SAFE_NO_PAD
        .decode(raw)
        .map_err(|_| TogetherCryptoError::InvalidKeyMaterial("malformed base64url token"))
}

/// Validates a relay room identifier against `services/together` (`^[A-Za-z0-9_-]{16,64}$`).
pub fn is_valid_room_id(room_id: &str) -> bool {
    (16..=64).contains(&room_id.len())
        && room_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Validates a peer member identifier (`^[A-Za-z0-9_-]{1,64}$`).
pub fn is_valid_member_id(member_id: &str) -> bool {
    (1..=64).contains(&member_id.len())
        && member_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Generates a random unpadded base64url token containing `byte_len` CSPRNG bytes.
pub fn generate_random_token(byte_len: usize) -> Result<String, TogetherCryptoError> {
    let mut buf = vec![0u8; byte_len];
    getrandom::fill(&mut buf).map_err(|_| TogetherCryptoError::RngFailure)?;
    Ok(encode_base64url(&buf))
}

/// Generates a checksummed 9-character Listen Together room invite code (`XXXX-XXXXX`) consisting
/// of 8 unambiguous CSPRNG characters (`40` bits entropy) plus a 9th `GF(32)` syndrome check char.
pub fn generate_together_short_code() -> Result<String, TogetherCryptoError> {
    let mut rnd = [0u8; 8];
    getrandom::fill(&mut rnd).map_err(|_| TogetherCryptoError::RngFailure)?;
    let mut indices = [0u8; 8];
    for (slot, &byte) in indices.iter_mut().zip(rnd.iter()) {
        *slot = byte & 0x1F;
    }
    let checksum = compute_short_code_checksum(&indices);
    let mut out = String::with_capacity(10);
    for (idx, &sym) in indices.iter().enumerate() {
        if idx == 4 {
            out.push('-');
        }
        out.push(char::from(CODE_ALPHABET[usize::from(sym)]));
    }
    out.push(char::from(CODE_ALPHABET[usize::from(checksum)]));
    Ok(out)
}

/// Backwards-compatible alias for [`generate_together_short_code`].
pub fn generate_short_room_code() -> Result<String, TogetherCryptoError> {
    generate_together_short_code()
}

/// Normalizes and checksum-validates a user-entered short room code (or `seaow-listen://` invite
/// link, ignoring spaces/hyphens/case) into canonical `XXXX-XXXXX`.
pub fn normalize_short_room_code(raw: &str) -> Result<String, TogetherCryptoError> {
    let (uri_host, code_part) = split_invite_relay_and_code(raw)?;
    if let Some(host) = uri_host {
        let _ = resolve_allowed_relay(Some(host), true)?;
    }
    normalize_code_part(code_part)
}

fn is_allowed_localhost(host_port: &str) -> bool {
    let Some((host, port_str)) = host_port.split_once(':') else {
        return false;
    };
    (host == "localhost" || host == "127.0.0.1")
        && matches!(port_str.parse::<u16>(), Ok(p) if p >= 10)
}

/// Pins a relay host or URL to `wss://together.seaow.com` (or `ws://localhost:<port>` in dev).
pub fn resolve_allowed_relay(
    raw_host_or_url: Option<&str>,
    allow_localhost: bool,
) -> Result<String, TogetherCryptoError> {
    let Some(raw) = raw_host_or_url.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(TOGETHER_RELAY_ORIGIN.to_owned());
    };
    let trimmed = raw.trim_end_matches('/');
    let stripped = trimmed
        .strip_prefix("wss://")
        .or_else(|| trimmed.strip_prefix("ws://"))
        .unwrap_or(trimmed);
    let lower = stripped.to_ascii_lowercase();
    if lower == TOGETHER_ALLOWED_PROD_HOST && !raw.starts_with("ws://") {
        return Ok(TOGETHER_RELAY_ORIGIN.to_owned());
    }
    if allow_localhost && is_allowed_localhost(&lower) && !raw.starts_with("wss://") {
        return Ok(format!("ws://{lower}"));
    }
    Err(TogetherCryptoError::InvalidRelayOrigin(raw.to_owned()))
}

/// 256-bit `AES-256-GCM` symmetric room key with redacted `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub struct TogetherRoomKey([u8; TOGETHER_KEY_LEN]);

impl fmt::Debug for TogetherRoomKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TogetherRoomKey([REDACTED 256-bit])")
    }
}

impl TogetherRoomKey {
    pub const fn from_bytes(bytes: [u8; TOGETHER_KEY_LEN]) -> Self {
        Self(bytes)
    }

    pub fn generate() -> Result<Self, TogetherCryptoError> {
        let mut bytes = [0u8; TOGETHER_KEY_LEN];
        getrandom::fill(&mut bytes).map_err(|_| TogetherCryptoError::RngFailure)?;
        Ok(Self(bytes))
    }

    pub fn from_base64url(encoded: &str) -> Result<Self, TogetherCryptoError> {
        let decoded = decode_base64url(encoded)?;
        let arr: [u8; TOGETHER_KEY_LEN] = decoded.try_into().map_err(|_| {
            TogetherCryptoError::InvalidKeyMaterial("room key must decode to exactly 32 bytes")
        })?;
        Ok(Self(arr))
    }

    pub fn to_base64url(&self) -> String {
        encode_base64url(&self.0)
    }

    pub const fn as_bytes(&self) -> &[u8; TOGETHER_KEY_LEN] {
        &self.0
    }
}

/// Derives a room-bound 256-bit `AES-256-GCM` key from high-entropy input key material (`>= 32`
/// bytes) via `HKDF-SHA256` using a `room_id`-bound salt and protocol domain-separation info.
pub fn derive_room_key_hkdf(
    ikm: &[u8],
    room_id: &str,
) -> Result<TogetherRoomKey, TogetherCryptoError> {
    if !is_valid_room_id(room_id) {
        return Err(TogetherCryptoError::InvalidRoomId(room_id.to_owned()));
    }
    if ikm.len() < TOGETHER_KEY_LEN {
        return Err(TogetherCryptoError::InvalidKeyMaterial(
            "HKDF input key material must be at least 256 bits (32 bytes)",
        ));
    }
    let salt = format!("seaow-music:together:hkdf:v{TOGETHER_PROTOCOL_VERSION}:{room_id}");
    let hk = Hkdf::<Sha256>::new(Some(salt.as_bytes()), ikm);
    let mut okm = [0u8; TOGETHER_KEY_LEN];
    hk.expand(HKDF_ROOM_KEY_INFO, &mut okm)
        .map_err(|_| TogetherCryptoError::InvalidKeyMaterial("HKDF-SHA256 expansion failed"))?;
    Ok(TogetherRoomKey(okm))
}

/// Decodes a high-entropy unpadded base64url room secret (`>= 256` bits) and derives the
/// room-bound `AES-256-GCM` key via `HKDF-SHA256`.
pub fn derive_high_entropy_room_key(
    secret_b64url: &str,
    room_id: &str,
) -> Result<TogetherRoomKey, TogetherCryptoError> {
    let ikm = decode_base64url(secret_b64url)?;
    derive_room_key_hkdf(&ikm, room_id)
}

/// Deterministic room ID and 256-bit `AES-256-GCM` key derived from a human short room code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedShortCodeRoom {
    pub canonical_code: String,
    pub relay_server: String,
    pub room_id: String,
    pub room_key: TogetherRoomKey,
}

/// Stretches a checksum-validated short room code (`XXXX-XXXXX`) via `PBKDF2-HMAC-SHA256` with
/// `210,000` iterations into an independent 128-bit `room_id` and 256-bit `AES-256-GCM` key.
pub fn derive_from_short_room_code(
    raw_code: &str,
    relay_server: Option<&str>,
    allow_localhost: bool,
) -> Result<DerivedShortCodeRoom, TogetherCryptoError> {
    let (uri_host, code_part) = split_invite_relay_and_code(raw_code)?;
    let canonical_code = normalize_code_part(code_part)?;
    let relay_server = resolve_allowed_relay(relay_server.or(uri_host), allow_localhost)?;
    let salt = format!("seaow-music:together:v2:{relay_server}");
    let mut derived = [0u8; TOGETHER_ROOM_TOKEN_LEN + TOGETHER_KEY_LEN];
    pbkdf2_hmac::<Sha256>(
        canonical_code.as_bytes(),
        salt.as_bytes(),
        TOGETHER_PBKDF2_ITERATIONS,
        &mut derived,
    );
    let room_id = encode_base64url(&derived[..TOGETHER_ROOM_TOKEN_LEN]);
    let mut key_bytes = [0u8; TOGETHER_KEY_LEN];
    key_bytes.copy_from_slice(&derived[TOGETHER_ROOM_TOKEN_LEN..]);
    Ok(DerivedShortCodeRoom {
        canonical_code,
        relay_server,
        room_id,
        room_key: TogetherRoomKey::from_bytes(key_bytes),
    })
}

/// Validates and stretches a production Listen Together invite code (`XXXX-XXXXX` or
/// `seaow-listen://together.seaow.com/XXXX-XXXXX`) pinned strictly to `wss://together.seaow.com`.
pub fn derive_together_short_code(raw_code: &str) -> Result<DerivedShortCodeRoom, TogetherCryptoError> {
    derive_from_short_room_code(raw_code, None, false)
}
