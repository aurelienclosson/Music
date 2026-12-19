//! Account session verification guard, offline `.seao` epoch coordination, and scrobbling clients.

pub mod account_guard;
pub mod lastfm;

pub use account_guard::{
    extract_sapisid_from_cookie_header, is_valid_cookie_header, parse_innertube_account_menu,
    purge_offline_seao_files, AccountCommitOutcome, AccountGuardError, AccountSessionGuard,
    AccountTransitionKind, CandidateCredentials, PersistedAccountIdentity, SignOutOutcome,
    StagedVerification, SubscriptionPlan, VerifiedAccountProfile,
};
