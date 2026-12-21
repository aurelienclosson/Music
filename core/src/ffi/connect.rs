//! UniFFI bindings for Listen Together E2E (`AES-256-GCM` + `PBKDF2-SHA256` 210k + `ReplayWindow`),
//! Seaow Connect hostname sanitization, and atomic [`AccountSessionGuard`] transitions.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::Value;

use crate::connect::{
    derive_from_short_room_code, derive_high_entropy_room_key, generate_together_short_code,
    sanitize_device_name, TogetherCryptoError, TogetherEnvelope, TogetherMessagePayload,
    TogetherRoomKey, TogetherRoomSession, TogetherSenderRole,
};
use crate::sync::{
    parse_innertube_account_menu, AccountGuardError, AccountSessionGuard, AccountTransitionKind,
    CandidateCredentials,
};

use super::FfiError;

fn map_together_err(err: TogetherCryptoError) -> FfiError {
    match err {
        TogetherCryptoError::InvalidRoomId(_)
        | TogetherCryptoError::InvalidSenderId(_)
        | TogetherCryptoError::InvalidRoomCode
        | TogetherCryptoError::InvalidRelayOrigin(_)
        | TogetherCryptoError::FrameTooLarge { .. } => FfiError::InvalidArgument {
            reason: err.to_string(),
        },
        TogetherCryptoError::InvalidPayload(reason) => FfiError::InvalidJson { reason },
        TogetherCryptoError::InvalidKeyMaterial(_)
        | TogetherCryptoError::InvalidSequence { .. }
        | TogetherCryptoError::MalformedEnvelope(_)
        | TogetherCryptoError::AuthenticationFailed
        | TogetherCryptoError::RngFailure => FfiError::Crypto {
            reason: err.to_string(),
        },
    }
}

fn map_guard_err(err: AccountGuardError) -> FfiError {
    match err {
        AccountGuardError::InvalidCredentials(_)
        | AccountGuardError::InvalidVerifiedProfile(_)
        | AccountGuardError::StaleEpoch { .. } => FfiError::InvalidArgument {
            reason: err.to_string(),
        },
        AccountGuardError::VerificationFailed(_) => FfiError::Crypto {
            reason: err.to_string(),
        },
        AccountGuardError::Io(_) => FfiError::Io {
            reason: err.to_string(),
        },
    }
}

/// Sender role bound into Listen Together `AES-256-GCM` room AAD across UniFFI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiTogetherSenderRole {
    Leader,
    Peer,
}

impl From<FfiTogetherSenderRole> for TogetherSenderRole {
    fn from(role: FfiTogetherSenderRole) -> Self {
        match role {
            FfiTogetherSenderRole::Leader => Self::Leader,
            FfiTogetherSenderRole::Peer => Self::Peer,
        }
    }
}

/// Derived Listen Together room parameters stretched via 210,000-iteration `PBKDF2-HMAC-SHA256`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiTogetherDerivedRoom {
    pub canonical_code: String,
    pub relay_server: String,
    pub room_id: String,
    pub room_key_base64url: String,
}

/// Sanitizes a Seaow Connect device hostname (`<= 64` Unicode chars, zero C0/C1/DEL/bidi controls).
#[uniffi::export]
pub fn ffi_connect_sanitize_device_name(raw_name: String) -> String {
    sanitize_device_name(&raw_name)
}

/// Generates a checksummed 9-character Listen Together invite code (`XXXX-XXXXX`) in 1 tap.
#[uniffi::export]
pub fn ffi_together_generate_short_code() -> Result<String, FfiError> {
    generate_together_short_code().map_err(map_together_err)
}

/// Stretches a short Listen Together room code (`XXXX-XXXXX`) via `PBKDF2-HMAC-SHA256` (210k).
#[uniffi::export]
pub fn ffi_together_derive_short_code(
    raw_code: String,
    relay_server: Option<String>,
    allow_localhost: bool,
) -> Result<FfiTogetherDerivedRoom, FfiError> {
    let derived =
        derive_from_short_room_code(&raw_code, relay_server.as_deref(), allow_localhost)
            .map_err(map_together_err)?;
    Ok(FfiTogetherDerivedRoom {
        canonical_code: derived.canonical_code,
        relay_server: derived.relay_server,
        room_id: derived.room_id,
        room_key_base64url: derived.room_key.to_base64url(),
    })
}

/// Derives a room-bound 256-bit `AES-256-GCM` key (unpadded base64url) via `HKDF-SHA256`.
#[uniffi::export]
pub fn ffi_together_derive_hkdf_key(
    secret_base64url: String,
    room_id: String,
) -> Result<String, FfiError> {
    let key = derive_high_entropy_room_key(&secret_base64url, &room_id).map_err(map_together_err)?;
    Ok(key.to_base64url())
}

/// Thread-safe Listen Together E2E room session exported to Kotlin / Swift via UniFFI.
#[derive(uniffi::Object)]
pub struct FfiTogetherRoomSession {
    inner: Mutex<TogetherRoomSession>,
}

#[uniffi::export]
impl FfiTogetherRoomSession {
    #[uniffi::constructor]
    pub fn new(
        room_id: String,
        room_key_base64url: String,
        local_sender_id: String,
        role: FfiTogetherSenderRole,
    ) -> Result<Arc<Self>, FfiError> {
        let key = TogetherRoomKey::from_base64url(&room_key_base64url).map_err(map_together_err)?;
        let session = TogetherRoomSession::new(room_id, key, local_sender_id, role.into())
            .map_err(map_together_err)?;
        Ok(Arc::new(Self {
            inner: Mutex::new(session),
        }))
    }

    pub fn outgoing_seq(&self) -> u64 {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).outgoing_seq()
    }

    pub fn seal_wire_frame(&self, plaintext: Vec<u8>) -> Result<Vec<u8>, FfiError> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let env = guard.seal_bytes(&plaintext).map_err(map_together_err)?;
        env.to_wire_bytes().map_err(map_together_err)
    }

    pub fn open_wire_frame(&self, wire_frame: Vec<u8>) -> Result<Vec<u8>, FfiError> {
        let env = TogetherEnvelope::from_wire_bytes(&wire_frame).map_err(map_together_err)?;
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.open_bytes(&env).map_err(map_together_err)
    }

    pub fn seal_message_json(&self, payload_json: String) -> Result<Vec<u8>, FfiError> {
        let payload: TogetherMessagePayload =
            serde_json::from_str(&payload_json).map_err(|_| FfiError::InvalidJson {
                reason: "Unable to prepare Listen Together update.".into(),
            })?;
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let env = guard.seal_message(payload).map_err(map_together_err)?;
        env.to_wire_bytes().map_err(map_together_err)
    }

    pub fn open_message_json(&self, wire_frame: Vec<u8>) -> Result<String, FfiError> {
        let env = TogetherEnvelope::from_wire_bytes(&wire_frame).map_err(map_together_err)?;
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let msg = guard.open_message(&env).map_err(map_together_err)?;
        serde_json::to_string(&msg).map_err(|_| FfiError::InvalidJson {
            reason: "Unable to read Listen Together update.".into(),
        })
    }

    pub fn snapshot_json(&self) -> Result<String, FfiError> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        serde_json::to_string(guard.snapshot()).map_err(|_| FfiError::InvalidJson {
            reason: "Unable to read Listen Together room state.".into(),
        })
    }
}

/// Outcome of an atomic verified account commit across UniFFI.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAccountCommitResult {
    pub account_id: String,
    pub display_name: String,
    pub session_epoch: u64,
    pub account_switched: bool,
    pub purge_offline_vault: bool,
    pub halt_playback: bool,
}

/// Outcome of an atomic sign-out across UniFFI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiSignOutResult {
    pub previous_account_id: Option<String>,
    pub session_epoch: u64,
    pub purge_offline_vault: bool,
    pub halt_playback: bool,
}

/// Thread-safe UniFFI wrapper around [`AccountSessionGuard`].
#[derive(uniffi::Object)]
pub struct FfiAccountSessionGuard {
    inner: AccountSessionGuard,
}

#[uniffi::export]
impl FfiAccountSessionGuard {
    #[uniffi::constructor]
    pub fn open(data_dir: String) -> Result<Arc<Self>, FfiError> {
        let trimmed = data_dir.trim();
        if trimmed.is_empty() {
            return Err(FfiError::InvalidArgument {
                reason: "Storage folder path cannot be empty.".into(),
            });
        }
        let inner = AccountSessionGuard::open(Path::new(trimmed)).map_err(map_guard_err)?;
        Ok(Arc::new(Self { inner }))
    }

    #[uniffi::constructor]
    pub fn in_memory() -> Arc<Self> {
        Arc::new(Self {
            inner: AccountSessionGuard::in_memory(),
        })
    }

    pub fn session_epoch(&self) -> u64 {
        self.inner.session_epoch()
    }

    pub fn active_account_id(&self) -> Option<String> {
        self.inner.active_identity().map(|id| id.account_id)
    }

    pub fn derive_offline_vault_key(&self) -> Option<Vec<u8>> {
        self.inner.derive_offline_vault_key().map(|k| k.to_vec())
    }

    pub fn commit_verified_account_menu(
        &self,
        cookie_header: String,
        authuser: String,
        page_id: Option<String>,
        cookie_scope_version: u32,
        account_menu_json: String,
    ) -> Result<FfiAccountCommitResult, FfiError> {
        let menu: Value = serde_json::from_str(&account_menu_json).map_err(|_| {
            FfiError::InvalidJson {
                reason: "Unable to read account verification response.".into(),
            }
        })?;
        let candidate = CandidateCredentials {
            cookie_header,
            sapisid: None,
            authuser,
            page_id,
            cookie_scope_version,
        };
        let outcome = self
            .inner
            .verify_and_commit(candidate, |staged| {
                parse_innertube_account_menu(&menu, staged.authuser(), staged.page_id())
                    .map_err(|e| e.to_string())
            })
            .map_err(map_guard_err)?;

        Ok(FfiAccountCommitResult {
            account_id: outcome.identity.account_id,
            display_name: outcome.identity.display_name,
            session_epoch: outcome.session_epoch,
            account_switched: matches!(outcome.transition, AccountTransitionKind::AccountSwitched { .. }),
            purge_offline_vault: outcome.purge_offline_vault,
            halt_playback: outcome.halt_playback,
        })
    }

    pub fn sign_out(&self) -> Result<FfiSignOutResult, FfiError> {
        let res = self.inner.sign_out().map_err(map_guard_err)?;
        Ok(FfiSignOutResult {
            previous_account_id: res.previous_account_id,
            session_epoch: res.session_epoch,
            purge_offline_vault: res.purge_offline_vault,
            halt_playback: res.halt_playback,
        })
    }
}
