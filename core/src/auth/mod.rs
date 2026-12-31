//! Pure-Rust Google / YouTube Music authentication, `SAPISIDHASH` request signing,
//! live InnerTube account verification, and v1.0.x session migration.
//!
//! Shared across Native Desktop and Native Android (`UniFFI`) with zero Tauri or WebView
//! dependencies:
//! - [`sapisid`]: Cookie header validation (CRLF/NUL rejection, 64 KiB cap), `SAPISID` /
//!   `__Secure-3PAPISID` / `__Secure-1PAPISID` extraction, `SAPISIDHASH` signing, and trusted
//!   Google/YouTube auth navigation allowlisting.
//! - [`cdp_login`]: Loopback Chrome DevTools Protocol (CDP) polling, YouTube cookie filtering,
//!   and best-effort `Browser.close` for ephemeral desktop sign-in.
//! - [`profile`]: Pure InnerTube `account_menu` / `accounts_list` parsers (Google Account full
//!   name `Prénom Nom`, `@handle`, avatar URL, channel ID, subscription tier).
//! - [`session`]: Thread-safe [`AuthStore`] storing [`AuthSnapshot`], live `account_menu` +
//!   `accounts_list` verification, v1.0.x `SavedIdentity` migration, HKDF-SHA256 `.seao` vault
//!   key derivation, and zeroizing sign-out.

pub mod bidi_login;
pub mod cdp_login;
pub mod profile;
pub mod sapisid;
pub mod session;

#[cfg(test)]
mod tests;

pub use bidi_login::poll_bidi_for_ytm_session;

pub use cdp_login::{
    build_ytm_cookie_header, is_google_account_landing_url, is_ytm_signed_in_url,
    poll_cdp_for_ytm_cookies, poll_cdp_for_ytm_session, CdpCapturedSession, CdpCookie,
    CdpLoginError, CdpTargetInfo, GOOGLE_YT_PASSIVE_SSO_URL, MUSIC_HOME_URL, YOUTUBE_SSO_URL,
};
pub use profile::{
    account_channel_id, account_handle, account_identity, classify_plan, google_account_full_name,
    resolve_verified_display_name,
};
pub use sapisid::{
    build_sapisidhash_header, build_sapisidhash_now, extract_authuser_from_url, extract_sapisid,
    is_trusted_auth_navigation, is_valid_cookie_header, parse_sapisid_cookies, sapisid_sha1_hex,
    validate_cookie_header, SapisidCookies, SignedAuthHeaders, GOOGLE_ACCOUNT_CHOOSER_URL,
    GOOGLE_LOGIN_URL, MAX_COOKIE_HEADER_BYTES, YOUTUBE_MUSIC_ORIGIN,
};
pub use session::{
    AuthCommitResult, AuthError, AuthSessionEvent, AuthSnapshot, AuthStore, SessionEventCallback,
    YTM_API_BASE, YTM_WEB_USER_AGENT,
};
