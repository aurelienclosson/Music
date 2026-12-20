//! Zero-jargon consumer error boundary (`CoreError`) for `seaowcore`.
//!
//! Translates internal transport, authentication, playback, storage, and scrobbling failures into
//! clean, localized (`"fr"` / `"en"`) consumer-facing sentences with zero cryptographic, protocol,
//! container, solver, or filesystem-path leakage.

use serde::{Deserialize, Serialize};

use crate::auth::{AuthError, CdpLoginError};
use crate::connect::{ConnectProtocolError, ConnectTransportError, TogetherCryptoError};
use crate::resolver::SolverError;
use crate::sync::account_guard::AccountGuardError;
use crate::sync::lastfm_http::LastFmError;

/// Coarse consumer error category shared across Rust Desktop and UniFFI Android/Swift callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CoreErrorKind {
    SignInRequired,
    PremiumRequired,
    AuthRejected,
    InvalidCredentials,
    InvalidInput,
    Network,
    ServiceUnavailable,
    PlaybackUnavailable,
    Storage,
}

/// Consumer-safe domain error returned across `SeaowRuntime` boundaries.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CoreError {
    #[error("{0}")]
    SignInRequired(String),
    #[error("{0}")]
    PremiumRequired(String),
    #[error("{0}")]
    AuthRejected(String),
    #[error("{0}")]
    InvalidCredentials(String),
    #[error("{0}")]
    InvalidInput(String),
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    ServiceUnavailable(String),
    #[error("{0}")]
    PlaybackUnavailable(String),
    #[error("{0}")]
    Storage(String),
}

const BANNED_JARGON_SUBSTRINGS: &[&str] = &[
    ".seao",
    "chacha20",
    "poly1305",
    "aes-256",
    "aes256",
    "hkdf",
    "pbkdf2",
    "ed25519",
    "minisign",
    "rquickjs",
    "quickjs",
    "oxc",
    "web_remix",
    "android_vr",
    "ios_music",
    "e2e",
    "aead",
    "csprng",
    "sapisid",
    "innertube",
    "json",
    "tokio",
    "websocket",
    "ciphertext",
    "js_solver",
    "smart flow",
];

fn contains_filesystem_path(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("c:\\")
        || lower.contains("d:\\")
        || lower.contains("/tmp/")
        || lower.contains("/home/")
        || lower.contains("/data/user/")
        || lower.contains("/var/")
        || lower.contains("/etc/")
        || lower.contains("appdata\\")
    {
        return true;
    }
    raw.split_whitespace().any(|tok| {
        let trimmed = tok.trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | ')' | ',' | ':'));
        (trimmed.starts_with('/') && trimmed.matches('/').count() >= 2)
            || (trimmed.len() >= 3
                && trimmed.as_bytes()[1] == b':'
                && (trimmed.as_bytes()[2] == b'\\' || trimmed.as_bytes()[2] == b'/'))
    })
}

fn contains_jargon_or_sentinel(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    if contains_filesystem_path(trimmed) {
        return true;
    }
    // Single-token snake_case internal sentinels (`service_unavailable`, `blocked_stream_host`, etc.)
    if !trimmed.contains(' ') && trimmed.contains('_') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    BANNED_JARGON_SUBSTRINGS.iter().any(|bad| lower.contains(bad))
}

impl CoreError {
    /// Returns the coarse [`CoreErrorKind`] category for this error.
    pub const fn kind(&self) -> CoreErrorKind {
        match self {
            Self::SignInRequired(_) => CoreErrorKind::SignInRequired,
            Self::PremiumRequired(_) => CoreErrorKind::PremiumRequired,
            Self::AuthRejected(_) => CoreErrorKind::AuthRejected,
            Self::InvalidCredentials(_) => CoreErrorKind::InvalidCredentials,
            Self::InvalidInput(_) => CoreErrorKind::InvalidInput,
            Self::Network(_) => CoreErrorKind::Network,
            Self::ServiceUnavailable(_) => CoreErrorKind::ServiceUnavailable,
            Self::PlaybackUnavailable(_) => CoreErrorKind::PlaybackUnavailable,
            Self::Storage(_) => CoreErrorKind::Storage,
        }
    }

    /// Returns the English consumer message stored in this error.
    pub fn message(&self) -> &str {
        match self {
            Self::SignInRequired(m)
            | Self::PremiumRequired(m)
            | Self::AuthRejected(m)
            | Self::InvalidCredentials(m)
            | Self::InvalidInput(m)
            | Self::Network(m)
            | Self::ServiceUnavailable(m)
            | Self::PlaybackUnavailable(m)
            | Self::Storage(m) => m.as_str(),
        }
    }

    /// Returns localized, zero-jargon consumer copy for `"fr"` or `"en"`.
    pub fn user_message(&self, lang: &str) -> String {
        let is_fr = lang.trim().to_ascii_lowercase().starts_with("fr");
        if !is_fr {
            return self.message().to_owned();
        }
        let lower = self.message().to_ascii_lowercase();
        match self.kind() {
            CoreErrorKind::SignInRequired => {
                if lower.contains("last.fm") {
                    "Veuillez d'abord connecter votre compte Last.fm.".into()
                } else {
                    "Veuillez vous connecter pour continuer.".into()
                }
            }
            CoreErrorKind::PremiumRequired => {
                "Un abonnement YouTube Music Premium est requis.".into()
            }
            CoreErrorKind::AuthRejected => {
                if lower.contains("last.fm") {
                    "Votre session Last.fm a expiré. Veuillez vous reconnecter.".into()
                } else if lower.contains("device") || lower.contains("linked") {
                    "Cet appareil n'est plus associé. Veuillez le jumeler à nouveau.".into()
                } else {
                    "Votre session a expiré. Veuillez vous reconnecter.".into()
                }
            }
            CoreErrorKind::InvalidCredentials => {
                if lower.contains("last.fm") {
                    "Identifiants Last.fm incorrects.".into()
                } else {
                    "Impossible de vérifier vos identifiants. Veuillez réessayer.".into()
                }
            }
            CoreErrorKind::InvalidInput => {
                if lower.contains("invite code") || lower.contains("9-character") {
                    "Code d'invitation invalide. Vérifiez les 9 caractères et réessayez.".into()
                } else if lower.contains("pairing code") || lower.contains("6-character") {
                    "Code d'association invalide. Vérifiez les 6 caractères et réessayez.".into()
                } else if lower.contains("last.fm") {
                    "Veuillez vérifier votre nom d'utilisateur et votre mot de passe Last.fm.".into()
                } else {
                    "Cette action n'a pas pu être validée. Veuillez réessayer.".into()
                }
            }
            CoreErrorKind::Network => {
                if lower.contains("last.fm") {
                    "Impossible de joindre Last.fm. Vérifiez votre connexion internet.".into()
                } else {
                    "Connexion indisponible. Vérifiez votre accès à internet et réessayez.".into()
                }
            }
            CoreErrorKind::ServiceUnavailable => {
                if lower.contains("last.fm") {
                    "La connexion Last.fm est momentanément indisponible.".into()
                } else {
                    "Le service est momentanément indisponible. Veuillez réessayer dans un instant.".into()
                }
            }
            CoreErrorKind::PlaybackUnavailable => {
                if lower.contains("video clip") {
                    "Aucun clip vidéo n'est disponible pour ce titre.".into()
                } else if lower.contains("cancelled") {
                    "Le téléchargement a été interrompu.".into()
                } else if lower.contains("no tracks") {
                    "Aucun titre disponible à télécharger dans cette sélection.".into()
                } else {
                    "Impossible de lire ce titre pour le moment.".into()
                }
            }
            CoreErrorKind::Storage => {
                "Impossible d'accéder aux fichiers enregistrés sur cet appareil.".into()
            }
        }
    }

    /// Classifies and scrubs an internal error string into a zero-jargon [`CoreError`].
    pub fn from_raw_message(raw: &str) -> Self {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();

        if lower == "signed out"
            || lower == "signin_required"
            || lower.contains("sign-in required")
            || lower.contains("please sign in")
        {
            return Self::SignInRequired("Please sign in to continue.".into());
        }
        if lower.contains("premium") && lower.contains("required") {
            return Self::PremiumRequired(
                "A YouTube Music Premium subscription is required.".into(),
            );
        }
        if lower == "auth_required"
            || lower == "auth_changed"
            || lower.contains("unauthorized")
            || lower.contains("authentication rejected")
            || lower.contains("session has expired")
        {
            return Self::AuthRejected("Your session has expired. Please sign in again.".into());
        }
        if lower == "aborted" || lower.contains("download was cancelled") {
            return Self::PlaybackUnavailable("Download was cancelled.".into());
        }
        if lower == "empty_collection" {
            return Self::PlaybackUnavailable(
                "This collection has no tracks available to download.".into(),
            );
        }
        if lower.contains("no video clip") || lower == "no video format" || lower.contains("video format") {
            return Self::PlaybackUnavailable("No video clip is available for this track.".into());
        }
        if lower == "no audio format"
            || lower.contains("not playable")
            || lower.contains("signature")
            || lower.contains("player script")
            || lower.contains("solver")
            || lower.contains("playback stream preparation")
        {
            return Self::PlaybackUnavailable("This track is unavailable right now.".into());
        }
        if lower.starts_with("invalid")
            || lower.contains("blocked_stream_host")
            || lower.contains("blocked_cover_host")
            || lower.contains("blocked_")
            || lower.contains("destination rejected")
            || lower.contains("rejected")
        {
            let clean = if !contains_jargon_or_sentinel(trimmed)
                && trimmed.ends_with('.')
                && trimmed.chars().next().is_some_and(char::is_uppercase)
            {
                trimmed.to_owned()
            } else {
                "Invalid request. Please try again.".into()
            };
            return Self::InvalidInput(clean);
        }
        if lower == "service_unavailable"
            || lower == "rate_limited"
            || lower.contains("playlist_snapshot_")
            || lower.contains("temporarily unavailable")
        {
            return Self::ServiceUnavailable(
                "Service is temporarily unavailable. Please try again shortly.".into(),
            );
        }
        if lower.contains("account_mismatch")
            || lower.contains("chunk_authentication_failed")
            || lower.contains("invalid_magic")
            || lower.contains("invalid_payload_length")
            || lower.contains("unreadable")
            || lower == "not_found"
        {
            return Self::Storage(
                "This downloaded track could not be opened. Please download it again.".into(),
            );
        }
        if lower.contains("network")
            || lower.contains("timed out")
            || lower.contains("timeout")
            || lower.contains("connect")
            || lower.contains("http")
            || lower.contains("status ")
            || lower.contains("fetch failed")
            || lower.contains("player request")
            || lower.contains("mobile player")
        {
            return Self::Network(
                "Connection unavailable. Check your internet connection and try again.".into(),
            );
        }

        if !contains_jargon_or_sentinel(trimmed) {
            return Self::PlaybackUnavailable(trimmed.to_owned());
        }
        Self::ServiceUnavailable("Something went wrong. Please try again.".into())
    }
}

/// Converts any raw error string into a localized (`"fr"` / `"en"`), zero-jargon consumer message.
pub fn friendly_error_message(raw: &str, lang: &str) -> String {
    CoreError::from_raw_message(raw).user_message(lang)
}

impl From<&str> for CoreError {
    fn from(raw: &str) -> Self {
        Self::from_raw_message(raw)
    }
}

impl From<String> for CoreError {
    fn from(raw: String) -> Self {
        Self::from_raw_message(&raw)
    }
}

impl From<CoreError> for String {
    fn from(err: CoreError) -> Self {
        err.to_string()
    }
}

impl From<AccountGuardError> for CoreError {
    fn from(err: AccountGuardError) -> Self {
        match err {
            AccountGuardError::InvalidCredentials(_) => {
                Self::InvalidCredentials(err.to_string())
            }
            AccountGuardError::VerificationFailed(_)
            | AccountGuardError::InvalidVerifiedProfile(_)
            | AccountGuardError::StaleEpoch { .. } => Self::AuthRejected(err.to_string()),
            AccountGuardError::Io(_) => Self::Storage(err.to_string()),
        }
    }
}

impl From<AuthError> for CoreError {
    fn from(err: AuthError) -> Self {
        match err {
            AuthError::SignInRequired => Self::SignInRequired(err.to_string()),
            AuthError::PremiumRequired => Self::PremiumRequired(err.to_string()),
            AuthError::InvalidCredentials(_) => Self::InvalidCredentials(err.to_string()),
            AuthError::AuthRejected => Self::AuthRejected(err.to_string()),
            AuthError::Network(_) => Self::Network(err.to_string()),
            AuthError::Guard(g) => Self::from(g),
        }
    }
}

impl From<LastFmError> for CoreError {
    fn from(err: LastFmError) -> Self {
        match err {
            LastFmError::Api { code: 4, .. } => {
                Self::InvalidCredentials("Incorrect Last.fm username or password.".into())
            }
            LastFmError::Api { code: 9, .. } => Self::AuthRejected(
                "Your Last.fm session expired. Please reconnect your account.".into(),
            ),
            LastFmError::Api { code: 6, .. } | LastFmError::InvalidParams(_) => {
                Self::InvalidInput("Please check your Last.fm username and password.".into())
            }
            LastFmError::MissingCredentials("session_key") => {
                Self::SignInRequired("Please connect your Last.fm account first.".into())
            }
            LastFmError::MissingCredentials(_)
            | LastFmError::Api {
                code: 10 | 26, ..
            } => Self::ServiceUnavailable("Last.fm sign-in is currently unavailable.".into()),
            LastFmError::Network(_) => {
                Self::Network("Unable to reach Last.fm. Check your internet connection.".into())
            }
            LastFmError::HttpStatus(_)
            | LastFmError::InvalidResponse(_)
            | LastFmError::Api { .. } => Self::ServiceUnavailable(
                "Last.fm is temporarily unavailable. Please try again later.".into(),
            ),
        }
    }
}

impl From<ConnectProtocolError> for CoreError {
    fn from(err: ConnectProtocolError) -> Self {
        match err {
            ConnectProtocolError::PeerOffline(_) => Self::Network(err.to_string()),
            _ => Self::InvalidInput(err.to_string()),
        }
    }
}

impl From<TogetherCryptoError> for CoreError {
    fn from(err: TogetherCryptoError) -> Self {
        match err {
            TogetherCryptoError::InvalidRoomCode
            | TogetherCryptoError::InvalidRoomId(_)
            | TogetherCryptoError::InvalidSenderId(_)
            | TogetherCryptoError::InvalidRelayOrigin(_)
            | TogetherCryptoError::FrameTooLarge { .. }
            | TogetherCryptoError::InvalidPayload(_) => Self::InvalidInput(err.to_string()),
            TogetherCryptoError::RngFailure => Self::ServiceUnavailable(err.to_string()),
            TogetherCryptoError::InvalidKeyMaterial(_)
            | TogetherCryptoError::InvalidSequence { .. }
            | TogetherCryptoError::MalformedEnvelope(_)
            | TogetherCryptoError::AuthenticationFailed => Self::AuthRejected(err.to_string()),
        }
    }
}

impl From<ConnectTransportError> for CoreError {
    fn from(err: ConnectTransportError) -> Self {
        match err {
            ConnectTransportError::InvalidInput(_) => Self::InvalidInput(err.to_string()),
            ConnectTransportError::Unauthorized => Self::AuthRejected(err.to_string()),
            ConnectTransportError::RateLimited { .. }
            | ConnectTransportError::HttpStatus { .. }
            | ConnectTransportError::Json(_) => Self::ServiceUnavailable(err.to_string()),
            ConnectTransportError::Network(_) => Self::Network(err.to_string()),
            ConnectTransportError::Protocol(p) => Self::from(p),
            ConnectTransportError::Crypto(c) => Self::from(c),
        }
    }
}

impl From<CdpLoginError> for CoreError {
    fn from(err: CdpLoginError) -> Self {
        match err {
            CdpLoginError::Cancelled | CdpLoginError::BrowserClosed => {
                Self::InvalidInput(err.to_string())
            }
            CdpLoginError::Timeout => Self::Network(err.to_string()),
            CdpLoginError::Protocol(_) => Self::ServiceUnavailable(err.to_string()),
        }
    }
}

impl From<SolverError> for CoreError {
    fn from(err: SolverError) -> Self {
        Self::PlaybackUnavailable(err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::FfiCoreError;

    fn assert_zero_jargon(msg: &str) {
        assert!(!msg.trim().is_empty(), "error message must not be empty");
        assert!(
            !contains_jargon_or_sentinel(msg),
            "consumer error leaked technical jargon or path: {msg:?}"
        );
    }

    #[test]
    fn every_core_and_ffi_error_variant_produces_zero_jargon_consumer_copy() {
        let samples: Vec<String> = vec![
            AuthError::SignInRequired.to_string(),
            AuthError::PremiumRequired.to_string(),
            AuthError::InvalidCredentials("SAPISID missing".into()).to_string(),
            AuthError::AuthRejected.to_string(),
            AuthError::Network("tokio dns timeout".into()).to_string(),
            AccountGuardError::InvalidCredentials("cookie".into()).to_string(),
            AccountGuardError::VerificationFailed("401".into()).to_string(),
            AccountGuardError::InvalidVerifiedProfile("account_id").to_string(),
            AccountGuardError::StaleEpoch { expected: 1, actual: 2 }.to_string(),
            AccountGuardError::Io("/tmp/Seaow/Music/identity.json permission denied".into()).to_string(),
            LastFmError::InvalidParams("api_sig".into()).to_string(),
            LastFmError::MissingCredentials("api_key").to_string(),
            LastFmError::Api { code: 4, message: "Invalid authentication token".into(), transient: false }.to_string(),
            LastFmError::HttpStatus(503).to_string(),
            LastFmError::Network("broken pipe".into()).to_string(),
            LastFmError::InvalidResponse("EOF at line 1".into()).to_string(),
            TogetherCryptoError::InvalidRoomId("r".into()).to_string(),
            TogetherCryptoError::InvalidSenderId("s".into()).to_string(),
            TogetherCryptoError::InvalidRoomCode.to_string(),
            TogetherCryptoError::InvalidRelayOrigin("ws://evil".into()).to_string(),
            TogetherCryptoError::InvalidKeyMaterial("hkdf").to_string(),
            TogetherCryptoError::InvalidSequence { sender_id: "p".into(), seq: 1, last_seen: Some(1) }.to_string(),
            TogetherCryptoError::MalformedEnvelope("magic").to_string(),
            TogetherCryptoError::FrameTooLarge { len: 70000, max: 65536 }.to_string(),
            TogetherCryptoError::AuthenticationFailed.to_string(),
            TogetherCryptoError::InvalidPayload("json".into()).to_string(),
            TogetherCryptoError::RngFailure.to_string(),
            ConnectProtocolError::InvalidIdentifier("id".into()).to_string(),
            ConnectProtocolError::EmptyDeviceName.to_string(),
            ConnectProtocolError::InvalidCommand { command: "x".into(), reason: "y".into() }.to_string(),
            ConnectProtocolError::UnknownPeer("p".into()).to_string(),
            ConnectProtocolError::PeerOffline("p".into()).to_string(),
            ConnectProtocolError::Json("eof".into()).to_string(),
            ConnectTransportError::InvalidInput("tok".into()).to_string(),
            ConnectTransportError::Unauthorized.to_string(),
            ConnectTransportError::RateLimited { retry_after_secs: 5 }.to_string(),
            ConnectTransportError::HttpStatus { status: 502, error: "bad_gateway".into() }.to_string(),
            ConnectTransportError::Network("websocket".into()).to_string(),
            ConnectTransportError::Json("json".into()).to_string(),
            CdpLoginError::Cancelled.to_string(),
            CdpLoginError::BrowserClosed.to_string(),
            CdpLoginError::Timeout.to_string(),
            CdpLoginError::Protocol("cdp ws".into()).to_string(),
            SolverError::EngineDisabled.to_string(),
            SolverError::InvalidInput("js".into()).to_string(),
            SolverError::UnknownPlayer("p1".into()).to_string(),
            SolverError::InvalidPlayerScript("oxc".into()).to_string(),
            SolverError::MissingChallengeFunction { player_id: "p1".into(), kind: "sig" }.to_string(),
            SolverError::ExecutionFailed { kind: "n", reason: "rquickjs".into() }.to_string(),
        ];

        for msg in &samples {
            assert_zero_jargon(msg);
        }

        let raw_inputs = [
            "WEB_REMIX: signed out; ANDROID_VR: signed out",
            "chunk_authentication_failed",
            "account_mismatch",
            "service_unavailable",
            "blocked_stream_host",
            "in-process JavaScript challenge solver (`rquickjs` / `oxc`) failed",
            "AES-256-GCM / ChaCha20-Poly1305 .seao v2 failure at /home/user/.local/share/Seaow/Music/offline/abc.seao",
            "I/O failure at C:\\Users\\Alice\\AppData\\Local\\Seaow\\Music\\taste.json",
        ];
        for raw in raw_inputs {
            let core_err = CoreError::from_raw_message(raw);
            assert_zero_jargon(core_err.message());
            assert_zero_jargon(&core_err.user_message("en"));
            assert_zero_jargon(&core_err.user_message("fr"));
            let ffi_err = FfiCoreError::from(core_err);
            assert_zero_jargon(&ffi_err.to_string());
        }
    }

    #[test]
    fn lastfm_error_codes_map_to_localized_consumer_messages() {
        let bad_login = CoreError::from(LastFmError::Api {
            code: 4,
            message: "Authentication Failed".into(),
            transient: false,
        });
        assert_eq!(bad_login.kind(), CoreErrorKind::InvalidCredentials);
        assert_eq!(bad_login.user_message("fr"), "Identifiants Last.fm incorrects.");
        assert_eq!(
            bad_login.user_message("en"),
            "Incorrect Last.fm username or password."
        );
    }
}
