//! Account session verification guard, offline `.seao` epoch coordination, and scrobbling clients.

pub mod account_guard;
pub mod lastfm;
pub mod lastfm_http;
pub mod lastfm_session;

pub use account_guard::{
    derive_offline_vault_key_for_account_id, derive_offline_vault_key_v1,
    extract_sapisid_from_cookie_header, is_valid_cookie_header, parse_innertube_account_menu,
    parse_persisted_identity, purge_offline_seao_files, AccountCommitOutcome, AccountGuardError,
    AccountSessionGuard, AccountTransitionKind, CandidateCredentials, LegacySavedIdentity,
    PersistedAccountIdentity, SignOutOutcome, StagedVerification, SubscriptionPlan,
    VerifiedAccountProfile,
};
pub use lastfm_http::{
    build_signed_form, compute_api_sig, md5_hex, LastFmCredentials, LastFmError, LastFmHttpClient,
    LastFmMobileSession, LastFmTrack, LASTFM_API_URL,
};
pub use lastfm_session::{
    resolve_app_lastfm_api_credentials, LastFmSessionStore, LastFmStatus, PersistedLastFmSession,
};
