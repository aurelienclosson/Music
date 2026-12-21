//! Strongly typed UniFFI records, enums, error boundary, and domain mapping helpers for
//! [`super::runtime::FfiSeaowRuntime`].

use serde::{de::DeserializeOwned, Serialize};

use crate::auth::{AuthError, AuthSnapshot};
use crate::catalog::model::Lyrics;
use crate::connect::{ConnectTransportError, DevicePlatform, TogetherCryptoError};
use crate::error::CoreError;
use crate::resolver::ResolvedVideoStream;
use crate::runtime::ResolvedPlaybackSource;
use crate::sync::account_guard::{AccountGuardError, SignOutOutcome, SubscriptionPlan};
use crate::sync::lastfm_http::LastFmError;
use crate::ytm::LikeStatus;

use super::catalog::FfiLyricsLine;
use super::connect::FfiSignOutResult;

/// High-level runtime error boundary surfaced as `FfiCoreException` in generated Kotlin bindings.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum FfiCoreError {
    /// Active Google/YouTube Music or third-party session is missing.
    #[error("{reason}")]
    SignInRequired { reason: String },

    /// Active account is on YouTube Music Free tier where playback/offline is blocked.
    #[error("{reason}")]
    PremiumRequired { reason: String },

    /// Session or credentials were rejected (`401`/`403` or wrong username/password).
    #[error("{reason}")]
    AuthRejected { reason: String },

    /// Caller passed an empty, malformed, or policy-disallowed parameter.
    #[error("{reason}")]
    InvalidArgument { reason: String },

    /// Caller supplied unreadable data or serialization failed.
    #[error("{reason}")]
    InvalidJson { reason: String },

    /// Upstream HTTPS / live connection failure.
    #[error("{reason}")]
    Network { reason: String },

    /// Room or offline container verification failure.
    #[error("{reason}")]
    Crypto { reason: String },

    /// Local storage, runtime initialization, or service unavailability error.
    #[error("{reason}")]
    Runtime { reason: String },
}

impl From<CoreError> for FfiCoreError {
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::SignInRequired(reason) => Self::SignInRequired { reason },
            CoreError::PremiumRequired(reason) => Self::PremiumRequired { reason },
            CoreError::AuthRejected(reason) | CoreError::InvalidCredentials(reason) => {
                Self::AuthRejected { reason }
            }
            CoreError::InvalidInput(reason) => Self::InvalidArgument { reason },
            CoreError::Network(reason) => Self::Network { reason },
            CoreError::ServiceUnavailable(reason)
            | CoreError::PlaybackUnavailable(reason)
            | CoreError::Storage(reason) => Self::Runtime { reason },
        }
    }
}

impl FfiCoreError {
    /// Returns the canonical PascalCase variant name used in C-ABI error envelopes.
    pub(crate) const fn kind_name(&self) -> &'static str {
        match self {
            Self::SignInRequired { .. } => "SignInRequired",
            Self::PremiumRequired { .. } => "PremiumRequired",
            Self::AuthRejected { .. } => "AuthRejected",
            Self::InvalidArgument { .. } => "InvalidArgument",
            Self::InvalidJson { .. } => "InvalidJson",
            Self::Network { .. } => "Network",
            Self::Crypto { .. } => "Crypto",
            Self::Runtime { .. } => "Runtime",
        }
    }
}

/// Subscription plan classification matching [`crate::sync::account_guard::SubscriptionPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum FfiSubscriptionPlan {
    Premium,
    Free,
    Unknown,
}

impl From<SubscriptionPlan> for FfiSubscriptionPlan {
    fn from(plan: SubscriptionPlan) -> Self {
        match plan {
            SubscriptionPlan::Premium => Self::Premium,
            SubscriptionPlan::Free => Self::Free,
            SubscriptionPlan::Unknown => Self::Unknown,
        }
    }
}

/// Verified authentication snapshot exported across UniFFI (intentionally omits raw cookies).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiAuthSnapshot {
    pub signed_in: bool,
    pub account_id: Option<String>,
    pub full_name: String,
    pub handle: Option<String>,
    pub avatar_url: Option<String>,
    pub channel_id: Option<String>,
    pub plan: FfiSubscriptionPlan,
    pub authuser: String,
    pub page_id: Option<String>,
    pub session_epoch: u64,
}

impl From<AuthSnapshot> for FfiAuthSnapshot {
    fn from(snap: AuthSnapshot) -> Self {
        Self {
            signed_in: snap.signed_in,
            account_id: snap.account_id,
            full_name: snap.full_name,
            handle: snap.handle,
            avatar_url: snap.avatar_url,
            channel_id: snap.channel_id,
            plan: snap.plan.into(),
            authuser: snap.authuser,
            page_id: snap.page_id,
            session_epoch: snap.session_epoch,
        }
    }
}

/// Resolved audio source for native playback (`is_offline == true` => local offline file).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiResolvedStream {
    pub track_id: String,
    pub is_offline: bool,
    pub offline_seao_path: Option<String>,
    pub mime_type: Option<String>,
    pub total_bytes: Option<u64>,
    pub chunk_size: Option<u32>,
    pub url: Option<String>,
    pub user_agent: Option<String>,
    pub expires_at: Option<u64>,
    pub ping_url: Option<String>,
}

impl From<ResolvedPlaybackSource> for FfiResolvedStream {
    fn from(src: ResolvedPlaybackSource) -> Self {
        match src {
            ResolvedPlaybackSource::Offline {
                track_id,
                offline_seao_path,
                mime_type,
                total_bytes,
                chunk_size,
            } => Self {
                track_id,
                is_offline: true,
                offline_seao_path: Some(offline_seao_path.to_string_lossy().into_owned()),
                mime_type: Some(mime_type),
                total_bytes: Some(total_bytes),
                chunk_size: Some(chunk_size),
                url: None,
                user_agent: None,
                expires_at: None,
                ping_url: None,
            },
            ResolvedPlaybackSource::Stream {
                track_id,
                url,
                user_agent,
                expires_at,
                ping_url,
            } => Self {
                track_id,
                is_offline: false,
                offline_seao_path: None,
                mime_type: None,
                total_bytes: None,
                chunk_size: None,
                url: Some(url),
                user_agent: Some(user_agent),
                expires_at: Some(expires_at),
                ping_url,
            },
        }
    }
}

/// Resolved video clip streams (`video_url` plus optional adaptive `audio_url`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiResolvedVideoStream {
    pub video_url: String,
    pub audio_url: Option<String>,
    pub user_agent: String,
    pub ping_url: Option<String>,
}

impl From<ResolvedVideoStream> for FfiResolvedVideoStream {
    fn from(v: ResolvedVideoStream) -> Self {
        Self {
            video_url: v.video_url,
            audio_url: v.audio_url,
            user_agent: v.user_agent,
            ping_url: v.ping_url,
        }
    }
}

/// Strongly typed lyrics payload returned by the 4-tier lyrics cascade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct FfiLyricsResult {
    pub lines: Vec<FfiLyricsLine>,
    pub synced: bool,
    pub source: Option<String>,
}

impl From<Lyrics> for FfiLyricsResult {
    fn from(lyrics: Lyrics) -> Self {
        Self {
            lines: lyrics.lines.into_iter().map(Into::into).collect(),
            synced: lyrics.synced,
            source: lyrics.source,
        }
    }
}

/// RAM-decrypted offline cover artwork bytes and validated MIME type.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiOfflineCoverBytes {
    pub bytes: Vec<u8>,
    pub mime_type: String,
}

pub(crate) fn map_sign_out(outcome: SignOutOutcome) -> FfiSignOutResult {
    FfiSignOutResult {
        previous_account_id: outcome.previous_account_id,
        session_epoch: outcome.session_epoch,
        purge_offline_vault: outcome.purge_offline_vault,
        halt_playback: outcome.halt_playback,
    }
}

pub(crate) fn map_auth_err(err: AuthError) -> FfiCoreError {
    match err {
        AuthError::InvalidCredentials(_)
        | AuthError::Guard(AccountGuardError::InvalidCredentials(_)) => {
            FfiCoreError::InvalidArgument {
                reason: err.to_string(),
            }
        }
        AuthError::Guard(ref g @ AccountGuardError::VerificationFailed(_)) => {
            FfiCoreError::Crypto {
                reason: g.to_string(),
            }
        }
        AuthError::Guard(other) => FfiCoreError::Runtime {
            reason: other.to_string(),
        },
        other => FfiCoreError::from(CoreError::from(other)),
    }
}

pub(crate) fn map_string_err(reason: String) -> FfiCoreError {
    FfiCoreError::from(CoreError::from_raw_message(&reason))
}

pub(crate) fn map_together_core_err(err: TogetherCryptoError) -> FfiCoreError {
    match err {
        TogetherCryptoError::InvalidRoomCode
        | TogetherCryptoError::InvalidRoomId(_)
        | TogetherCryptoError::InvalidSenderId(_)
        | TogetherCryptoError::InvalidRelayOrigin(_)
        | TogetherCryptoError::FrameTooLarge { .. } => FfiCoreError::InvalidArgument {
            reason: err.to_string(),
        },
        TogetherCryptoError::InvalidPayload(_) => FfiCoreError::InvalidJson {
            reason: err.to_string(),
        },
        TogetherCryptoError::InvalidKeyMaterial(_)
        | TogetherCryptoError::InvalidSequence { .. }
        | TogetherCryptoError::MalformedEnvelope(_)
        | TogetherCryptoError::AuthenticationFailed => FfiCoreError::Crypto {
            reason: err.to_string(),
        },
        TogetherCryptoError::RngFailure => FfiCoreError::Runtime {
            reason: err.to_string(),
        },
    }
}

pub(crate) fn map_connect_err(err: ConnectTransportError) -> FfiCoreError {
    match err {
        ConnectTransportError::Json(_) => FfiCoreError::InvalidJson {
            reason: err.to_string(),
        },
        ConnectTransportError::Crypto(crypto) => map_together_core_err(crypto),
        ConnectTransportError::RateLimited { .. }
        | ConnectTransportError::HttpStatus { .. }
        | ConnectTransportError::Network(_) => FfiCoreError::Network {
            reason: err.to_string(),
        },
        other => FfiCoreError::from(CoreError::from(other)),
    }
}

pub(crate) fn map_lastfm_err(err: LastFmError) -> FfiCoreError {
    match err {
        LastFmError::InvalidResponse(_) => FfiCoreError::InvalidJson {
            reason: err.to_string(),
        },
        other => FfiCoreError::from(CoreError::from(other)),
    }
}

pub(crate) fn to_json_string<T: Serialize>(value: &T) -> Result<String, FfiCoreError> {
    serde_json::to_string(value).map_err(|_| FfiCoreError::InvalidJson {
        reason: "Unable to prepare the requested data.".into(),
    })
}

pub(crate) fn from_json_str<T: DeserializeOwned>(raw: &str) -> Result<T, FfiCoreError> {
    serde_json::from_str(raw).map_err(|_| FfiCoreError::InvalidJson {
        reason: "Unable to read the requested data.".into(),
    })
}

pub(crate) fn parse_like_status(raw: &str) -> Result<LikeStatus, FfiCoreError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "like" | "liked" => Ok(LikeStatus::Like),
        "removelike" | "remove_like" | "remove" | "indifferent" | "none" | "neutral" => {
            Ok(LikeStatus::RemoveLike)
        }
        "dislike" | "disliked" => Ok(LikeStatus::Dislike),
        _ => Err(FfiCoreError::InvalidArgument {
            reason: "Unsupported rating action.".into(),
        }),
    }
}

pub(crate) fn parse_device_platform(raw: &str) -> Result<DevicePlatform, FfiCoreError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "android" => Ok(DevicePlatform::Android),
        "windows" => Ok(DevicePlatform::Windows),
        "linux" => Ok(DevicePlatform::Linux),
        "macos" | "mac" => Ok(DevicePlatform::Macos),
        "web" => Ok(DevicePlatform::Web),
        _ => Err(FfiCoreError::InvalidArgument {
            reason: "Unsupported device type.".into(),
        }),
    }
}
