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

pub(crate) const BANNED_JARGON_SUBSTRINGS: &[&str] = &[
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
    "os error",
    "failed to fill whole buffer",
    "unexpected end of file",
    "permission denied",
    "no such file or directory",
    "is a directory",
    "taste profile",
    "read-only file system",
    "no space left on device",
    "broken pipe",
    "cannot find the file",
    "access is denied",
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

pub(crate) fn contains_jargon_or_sentinel(raw: &str) -> bool {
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
                if lower.contains("not available on this device") {
                    "Cette fonctionnalité n'est pas disponible sur cet appareil.".into()
                } else if lower.contains("sign-in was cancelled") {
                    "La connexion a été annulée.".into()
                } else if lower.contains("sign-in window was closed") {
                    "La fenêtre de connexion a été fermée avant la fin.".into()
                } else if lower.contains("no ready update") {
                    "Aucune mise à jour prête à être installée.".into()
                } else if lower.contains("invite code") || lower.contains("9-character") {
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
                if lower.contains("sign-in timed out") {
                    "La connexion a expiré. Veuillez réessayer.".into()
                } else if lower.contains("check for updates") {
                    "Impossible de vérifier les mises à jour. Vérifiez votre connexion internet.".into()
                } else if lower.contains("last.fm") {
                    "Impossible de joindre Last.fm. Vérifiez votre connexion internet.".into()
                } else {
                    "Connexion indisponible. Vérifiez votre accès à internet et réessayez.".into()
                }
            }
            CoreErrorKind::ServiceUnavailable => {
                if lower.contains("no compatible web browser")
                    || lower.contains("no supported browser")
                {
                    "Aucun navigateur compatible n'a été détecté sur cet appareil.".into()
                } else if lower.contains("unable to complete sign-in") {
                    "Impossible de finaliser la connexion avec votre navigateur. Veuillez réessayer."
                        .into()
                } else if lower.contains("verify the update") {
                    "Impossible de vérifier la mise à jour. Veuillez réessayer plus tard.".into()
                } else if lower.contains("start the update") {
                    "Impossible de lancer l'installation de la mise à jour.".into()
                } else if lower.contains("no ready update") {
                    "Aucune mise à jour prête à être installée.".into()
                } else if lower.contains("last.fm") {
                    "La connexion Last.fm est momentanément indisponible.".into()
                } else if lower.contains("this content is unavailable") {
                    "Ce contenu est indisponible pour le moment.".into()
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
                if lower.contains("downloaded") || lower.contains("download it again") {
                    "Impossible d'ouvrir ce titre hors ligne. Veuillez le retélécharger.".into()
                } else {
                    "Impossible d'accéder aux fichiers enregistrés sur cet appareil.".into()
                }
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
        if lower.contains("account_mismatch")
            || lower.contains("chunk_authentication_failed")
            || lower.contains("invalid_magic")
            || lower.contains("invalid_payload_length")
            || lower.contains("invalid_header_reserved")
            || lower.contains("invalid_chunk_size")
            || lower.contains("invalid_chunk_index")
            || lower.contains("payload_too_large")
            || lower.contains("unreadable")
            || lower == "not_found"
            || lower.contains("failed to fill whole buffer")
            || lower.contains("unexpected end of file")
            || lower.contains("downloaded track could not be opened")
        {
            return Self::Storage(
                "This downloaded track could not be opened. Please download it again.".into(),
            );
        }
        if lower.contains("(os error ")
            || lower.contains("os error")
            || lower.contains("no such file or directory")
            || lower.contains("permission denied")
            || lower.contains("is a directory")
            || lower.contains("broken pipe")
            || lower.contains("read-only file system")
            || lower.contains("no space left on device")
            || lower.contains("taste profile")
            || lower.contains("file not found")
            || lower.contains("cannot find the file")
            || lower.contains("access is denied")
            || lower.contains("unable to access saved files")
        {
            return Self::Storage("Unable to access saved files on this device.".into());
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
        if lower == "page_unavailable" || lower.contains("this content is unavailable") {
            return Self::ServiceUnavailable("This content is unavailable right now.".into());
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
#[path = "error_tests.rs"]
mod tests;
