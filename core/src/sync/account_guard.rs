//! Atomic account session identity guard and `.seao` offline vault epoch controller.
//!
//! Enforces `docs/architecture.md` Section 3 across Native Desktop and Native Android (`UniFFI`):
//! candidate credentials stage in memory only (`StagedVerification`) without writing `identity.json`
//! or rotating `session_epoch` until verification passes; failed logins roll back atomically;
//! same-account refreshes (including v1.0.x `SavedIdentity` upgrades) preserve `.seao` vaults;
//! different-account switches and `sign_out()` rotate `session_epoch`, scrub in-memory secrets,
//! and signal `.seao` purge.

use std::{fs, future::Future, io, path::{Path, PathBuf}, sync::Mutex};

use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Sha256;

use crate::auth::profile::{account_channel_id, account_identity, classify_plan};
use crate::auth::sapisid::{zeroize_bytes, zeroize_string};
use crate::library::fs_secure;

/// Maximum permitted length for raw HTTP `Cookie` headers (64 KiB).
pub const MAX_COOKIE_HEADER_BYTES: usize = crate::auth::sapisid::MAX_COOKIE_HEADER_BYTES;
const OFFLINE_KEY_INFO: &[u8] = b"seaow-music-offline-account-key-v2";
const LEGACY_ACCOUNT_PREFIX: &str = "legacy:";
const MOBILE_COOKIE_SCOPE_VERSION: u32 = 1;

/// Errors returned by [`AccountSessionGuard`] during staging, verification, persistence, or commit.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AccountGuardError {
    #[error("invalid candidate credentials: {0}")]
    InvalidCredentials(String),
    #[error("account credential verification failed: {0}")]
    VerificationFailed(String),
    #[error("verified profile missing required identity field: {0}")]
    InvalidVerifiedProfile(&'static str),
    #[error("concurrent session epoch change aborted commit (expected {expected}, actual {actual})")]
    StaleEpoch { expected: u64, actual: u64 },
    #[error("secure identity storage I/O error: {0}")]
    Io(String),
}

/// YouTube Music account subscription tier classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SubscriptionPlan {
    Premium,
    Free,
    #[default]
    Unknown,
}

/// Unverified candidate credentials staged in memory prior to `account_menu` verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateCredentials {
    pub cookie_header: String,
    pub sapisid: Option<String>,
    pub authuser: String,
    pub page_id: Option<String>,
    pub cookie_scope_version: u32,
}

/// Extracts `SAPISID` (or fallback `__Secure-3PAPISID` / `__Secure-1PAPISID` / `APISID`) from a
/// semicolon-delimited HTTP `Cookie` header.
pub fn extract_sapisid_from_cookie_header(cookie_header: &str) -> Option<String> {
    crate::auth::sapisid::extract_sapisid(cookie_header)
}

/// Validates that a cookie header is non-empty, within 64 KiB, and free of control/CRLF injection.
pub fn is_valid_cookie_header(cookie_header: &str) -> bool {
    crate::auth::sapisid::is_valid_cookie_header(cookie_header)
}

/// Verified account metadata returned by the caller's upstream identity check (e.g. `account_menu`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedAccountProfile {
    pub account_id: String,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub plan: SubscriptionPlan,
}

/// Legacy v1.0.x snake_case `identity.json` format written by `apps/desktop/shell` (`SavedIdentity`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LegacySavedIdentity {
    #[serde(default)]
    pub authuser: String,
    #[serde(default)]
    pub page_id: Option<String>,
    #[serde(default)]
    pub cookie_header: Option<String>,
    #[serde(default)]
    pub sapisid: Option<String>,
    #[serde(default)]
    pub cookie_scope_version: u32,
    #[serde(default)]
    pub name: Option<String>,
}

/// Committed account session persisted atomically (`0600`) to `identity.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedAccountIdentity {
    pub account_id: String,
    pub authuser: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub plan: SubscriptionPlan,
    pub cookie_header: String,
    pub sapisid: String,
    #[serde(default)]
    pub cookie_scope_version: u32,
}

/// In-memory staged verification token bound to the `session_epoch` observed at staging time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedVerification {
    expected_epoch: u64,
    cookie_header: String,
    sapisid: String,
    authuser: String,
    page_id: Option<String>,
    cookie_scope_version: u32,
}

impl StagedVerification {
    pub const fn expected_epoch(&self) -> u64 { self.expected_epoch }
    pub fn cookie_header(&self) -> &str { &self.cookie_header }
    pub fn sapisid(&self) -> &str { &self.sapisid }
    pub fn authuser(&self) -> &str { &self.authuser }
    pub fn page_id(&self) -> Option<&str> { self.page_id.as_deref() }
    pub const fn cookie_scope_version(&self) -> u32 { self.cookie_scope_version }
}

/// Classification of a verified account commit transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountTransitionKind {
    InitialSignIn,
    SameAccountRefresh,
    AccountSwitched { previous_account_id: String },
}

/// Outcome of a committed account verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountCommitOutcome {
    pub identity: PersistedAccountIdentity,
    pub session_epoch: u64,
    pub transition: AccountTransitionKind,
    pub purge_offline_vault: bool,
    pub halt_playback: bool,
}

/// Outcome of an explicit account sign-out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignOutOutcome {
    pub previous_account_id: Option<String>,
    pub session_epoch: u64,
    pub purge_offline_vault: bool,
    pub halt_playback: bool,
}

#[derive(Debug)]
struct GuardState {
    active: Option<PersistedAccountIdentity>,
    session_epoch: u64,
}

/// Atomic account session guard serializing verification, `identity.json` persistence,
/// `session_epoch` rotation, and `.seao` offline vault purge signalling.
pub struct AccountSessionGuard {
    state: Mutex<GuardState>,
    identity_file: Option<PathBuf>,
    ephemeral_cookie_file: Option<PathBuf>,
    master_key: [u8; 32],
}

impl Drop for AccountSessionGuard {
    fn drop(&mut self) {
        zeroize_bytes(&mut self.master_key);
        if let Ok(mut guard) = self.state.lock() {
            if let Some(ref mut active) = guard.active {
                zeroize_string(&mut active.cookie_header);
                zeroize_string(&mut active.sapisid);
            }
        }
    }
}

fn load_or_create_master_key(path: &Path) -> Result<[u8; 32], AccountGuardError> {
    if let Ok(existing) = fs::read(path) {
        if existing.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&existing);
            let _ = fs_secure::set_private_file_permissions(path);
            return Ok(key);
        }
    }
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|_| AccountGuardError::Io("CSPRNG unavailable for master.key".into()))?;
    fs_secure::write_private_atomic(path, &key).map_err(|e| AccountGuardError::Io(e.to_string()))?;
    Ok(key)
}

fn sanitize_non_empty_token(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed: String = cleaned.trim().chars().take(max_chars).collect();
    let final_str = trimmed.trim();
    (!final_str.is_empty()).then(|| final_str.to_owned())
}

fn hkdf_vault_key(master_key: &[u8; 32], salt: &str) -> Option<[u8; 32]> {
    let hk = Hkdf::<Sha256>::new(Some(salt.as_bytes()), master_key);
    let mut okm = [0u8; 32];
    hk.expand(OFFLINE_KEY_INFO, &mut okm).ok()?;
    Some(okm)
}

/// Derives the v1.0.x-compatible 256-bit `.seao` v2 offline key via `HKDF-SHA256` using salt
/// `SEAOW-OFFLINE-ACCOUNT-V2:{authuser}:{page_id_or_default}` (matching `apps/desktop/shell`).
pub fn derive_offline_vault_key_v1(master_key: &[u8; 32], authuser: &str, page_id: Option<&str>) -> Option<[u8; 32]> {
    let au = match authuser.trim() { "" => "0", v => v };
    let pid = page_id.map(str::trim).filter(|p| !p.is_empty() && *p != "none").unwrap_or("default");
    hkdf_vault_key(master_key, &format!("SEAOW-OFFLINE-ACCOUNT-V2:{au}:{pid}"))
}

/// Derives a 256-bit `.seao` v2 offline key salted strictly with `account_id`
/// (`SEAOW-OFFLINE-ACCOUNT-V2:{account_id}`) when no `authuser`/`page_id` slot is present.
pub fn derive_offline_vault_key_for_account_id(master_key: &[u8; 32], account_id: &str) -> Option<[u8; 32]> {
    let id = account_id.trim();
    (!id.is_empty()).then(|| hkdf_vault_key(master_key, &format!("SEAOW-OFFLINE-ACCOUNT-V2:{id}"))).flatten()
}

/// Parses either camelCase [`PersistedAccountIdentity`] or legacy v1.0.x snake_case
/// [`LegacySavedIdentity`] JSON without forcing re-login on upgrade.
pub fn parse_persisted_identity(raw: &str, android: bool) -> Option<PersistedAccountIdentity> {
    if let Ok(saved) = serde_json::from_str::<PersistedAccountIdentity>(raw) {
        if !saved.account_id.trim().is_empty()
            && is_valid_cookie_header(&saved.cookie_header)
            && !saved.sapisid.trim().is_empty()
        {
            return Some(saved);
        }
    }
    let legacy = serde_json::from_str::<LegacySavedIdentity>(raw).ok()?;
    if android && legacy.cookie_scope_version != MOBILE_COOKIE_SCOPE_VERSION {
        return None;
    }
    let cookie_header = legacy.cookie_header.filter(|c| is_valid_cookie_header(c))?;
    let sapisid = legacy
        .sapisid
        .and_then(|s| sanitize_non_empty_token(&s, 256))
        .or_else(|| extract_sapisid_from_cookie_header(&cookie_header))?;
    let authuser = sanitize_non_empty_token(&legacy.authuser, 16).unwrap_or_else(|| "0".to_owned());
    let page_id = legacy.page_id.and_then(|p| sanitize_non_empty_token(&p, 128)).filter(|p| p != "none");
    let display_name = legacy.name.and_then(|n| sanitize_non_empty_token(&n, 140)).unwrap_or_default();
    let account_id = format!("{LEGACY_ACCOUNT_PREFIX}{authuser}:{}", page_id.as_deref().unwrap_or("default"));
    Some(PersistedAccountIdentity {
        account_id,
        authuser,
        page_id,
        channel_id: None,
        display_name,
        avatar_url: None,
        plan: SubscriptionPlan::Unknown,
        cookie_header: cookie_header.trim().to_owned(),
        sapisid,
        cookie_scope_version: legacy.cookie_scope_version,
    })
}

fn is_legacy_same_account_upgrade(prev: &PersistedAccountIdentity, staged: &StagedVerification, display_name: &str) -> bool {
    prev.account_id.starts_with(LEGACY_ACCOUNT_PREFIX)
        && prev.authuser == staged.authuser
        && prev.page_id == staged.page_id
        && (prev.sapisid == staged.sapisid || prev.display_name.is_empty() || prev.display_name == display_name)
}

impl AccountSessionGuard {
    /// Opens an [`AccountSessionGuard`] backed by `<data_dir>/identity.json` and `<data_dir>/master.key`
    /// with strict `0700`/`0600` permissions, reading both camelCase and legacy v1.0.x `SavedIdentity`.
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, AccountGuardError> {
        let dir = data_dir.as_ref();
        fs_secure::ensure_private_dir(dir).map_err(|e| AccountGuardError::Io(e.to_string()))?;
        let identity_file = dir.join("identity.json");
        let ephemeral_cookie_file = dir.join("yt-cookies.txt");
        let _ = fs::remove_file(&ephemeral_cookie_file);
        let master_key = load_or_create_master_key(&dir.join("master.key"))?;

        let mut active = None;
        let mut session_epoch = 0;
        if let Ok(raw) = fs::read_to_string(&identity_file) {
            if let Some(saved) = parse_persisted_identity(&raw, cfg!(target_os = "android")) {
                active = Some(saved);
                session_epoch = 1;
            }
        }
        Ok(Self {
            state: Mutex::new(GuardState { active, session_epoch }),
            identity_file: Some(identity_file),
            ephemeral_cookie_file: Some(ephemeral_cookie_file),
            master_key,
        })
    }

    /// Creates an ephemeral in-memory [`AccountSessionGuard`] (useful for headless tests).
    pub fn in_memory() -> Self {
        let mut master_key = [0u8; 32];
        let _ = getrandom::fill(&mut master_key);
        Self {
            state: Mutex::new(GuardState { active: None, session_epoch: 0 }),
            identity_file: None,
            ephemeral_cookie_file: None,
            master_key,
        }
    }

    pub fn session_epoch(&self) -> u64 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).session_epoch
    }

    pub fn active_identity(&self) -> Option<PersistedAccountIdentity> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).active.clone()
    }

    pub fn identity_file(&self) -> Option<&Path> {
        self.identity_file.as_deref()
    }

    /// Derives the account-bound 256-bit `.seao` v2 offline key via `HKDF-SHA256` using v1.0.x salt
    /// `SEAOW-OFFLINE-ACCOUNT-V2:{authuser}:{page_id_or_default}` whenever `authuser`/`page_id` is
    /// present, falling back to `account_id` otherwise. Returns `None` when signed out or on `Free`.
    pub fn derive_offline_vault_key(&self) -> Option<[u8; 32]> {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let active = guard.active.as_ref()?;
        if active.plan == SubscriptionPlan::Free {
            return None;
        }
        if !active.authuser.trim().is_empty() || active.page_id.is_some() {
            derive_offline_vault_key_v1(&self.master_key, &active.authuser, active.page_id.as_deref())
        } else {
            derive_offline_vault_key_for_account_id(&self.master_key, &active.account_id)
        }
    }

    /// Derives the `account_id`-only `.seao` v2 offline vault key (`SEAOW-OFFLINE-ACCOUNT-V2:{account_id}`).
    pub fn derive_account_id_vault_key(&self) -> Option<[u8; 32]> {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let active = guard.active.as_ref()?;
        if active.plan == SubscriptionPlan::Free {
            return None;
        }
        derive_offline_vault_key_for_account_id(&self.master_key, &active.account_id)
    }

    /// Validates and stages candidate credentials in memory without touching `identity.json` or epoch.
    pub fn stage_candidate(&self, candidate: CandidateCredentials) -> Result<StagedVerification, AccountGuardError> {
        if !is_valid_cookie_header(&candidate.cookie_header) {
            return Err(AccountGuardError::InvalidCredentials("malformed or empty cookie header".into()));
        }
        let cookie_header = candidate.cookie_header.trim().to_owned();
        let sapisid = candidate
            .sapisid
            .and_then(|s| sanitize_non_empty_token(&s, 256))
            .or_else(|| extract_sapisid_from_cookie_header(&cookie_header))
            .ok_or_else(|| AccountGuardError::InvalidCredentials("missing SAPISID cookie".into()))?;
        let authuser = sanitize_non_empty_token(&candidate.authuser, 16).unwrap_or_else(|| "0".to_owned());
        let page_id = candidate.page_id.and_then(|p| sanitize_non_empty_token(&p, 128)).filter(|p| p != "none");
        Ok(StagedVerification {
            expected_epoch: self.session_epoch(),
            cookie_header,
            sapisid,
            authuser,
            page_id,
            cookie_scope_version: candidate.cookie_scope_version,
        })
    }

    /// Commits a previously staged credential candidate after upstream verification succeeds.
    pub fn commit_staged(
        &self,
        staged: StagedVerification,
        profile: VerifiedAccountProfile,
    ) -> Result<AccountCommitOutcome, AccountGuardError> {
        let account_id = sanitize_non_empty_token(&profile.account_id, 128)
            .ok_or(AccountGuardError::InvalidVerifiedProfile("account_id"))?;
        let display_name = sanitize_non_empty_token(&profile.display_name, 140)
            .ok_or(AccountGuardError::InvalidVerifiedProfile("display_name"))?;
        let avatar_url = profile
            .avatar_url
            .map(|u| u.trim().to_owned())
            .filter(|u| u.starts_with("https://") && !u.chars().any(char::is_control));
        let channel_id = profile.channel_id.and_then(|c| sanitize_non_empty_token(&c, 64));

        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.session_epoch != staged.expected_epoch {
            return Err(AccountGuardError::StaleEpoch {
                expected: staged.expected_epoch,
                actual: guard.session_epoch,
            });
        }
        let (transition, next_epoch, purge_offline_vault) = match guard.active.as_ref() {
            None => (AccountTransitionKind::InitialSignIn, guard.session_epoch.saturating_add(1), false),
            Some(prev) if prev.account_id == account_id || is_legacy_same_account_upgrade(prev, &staged, &display_name) => {
                (AccountTransitionKind::SameAccountRefresh, guard.session_epoch, false)
            }
            Some(prev) => (
                AccountTransitionKind::AccountSwitched { previous_account_id: prev.account_id.clone() },
                guard.session_epoch.saturating_add(1),
                true,
            ),
        };
        let next_identity = PersistedAccountIdentity {
            account_id,
            authuser: staged.authuser,
            page_id: staged.page_id,
            channel_id,
            display_name,
            avatar_url,
            plan: profile.plan,
            cookie_header: staged.cookie_header,
            sapisid: staged.sapisid,
            cookie_scope_version: staged.cookie_scope_version,
        };
        if let Some(ref path) = self.identity_file {
            let serialized = serde_json::to_vec(&next_identity).map_err(|e| AccountGuardError::Io(e.to_string()))?;
            fs_secure::write_private_atomic(path, &serialized).map_err(|e| AccountGuardError::Io(e.to_string()))?;
        }
        let halt_playback = purge_offline_vault || next_identity.plan == SubscriptionPlan::Free;
        if let Some(mut old) = guard.active.replace(next_identity.clone()) {
            zeroize_string(&mut old.cookie_header);
            zeroize_string(&mut old.sapisid);
        }
        guard.session_epoch = next_epoch;
        Ok(AccountCommitOutcome {
            identity: next_identity,
            session_epoch: next_epoch,
            transition,
            purge_offline_vault,
            halt_playback,
        })
    }

    pub fn verify_and_commit<F>(&self, candidate: CandidateCredentials, verifier: F) -> Result<AccountCommitOutcome, AccountGuardError>
    where
        F: FnOnce(&StagedVerification) -> Result<VerifiedAccountProfile, String>,
    {
        let staged = self.stage_candidate(candidate)?;
        let profile = verifier(&staged).map_err(AccountGuardError::VerificationFailed)?;
        self.commit_staged(staged, profile)
    }

    pub async fn verify_and_commit_async<F, Fut>(
        &self,
        candidate: CandidateCredentials,
        verifier: F,
    ) -> Result<AccountCommitOutcome, AccountGuardError>
    where
        F: FnOnce(StagedVerification) -> Fut,
        Fut: Future<Output = Result<(StagedVerification, VerifiedAccountProfile), String>>,
    {
        let staged = self.stage_candidate(candidate)?;
        let (returned_staged, profile) = verifier(staged).await.map_err(AccountGuardError::VerificationFailed)?;
        self.commit_staged(returned_staged, profile)
    }

    /// Signs out atomically: deletes `identity.json`, zeroes in-memory credentials, increments
    /// `session_epoch`, and signals `.seao` vault purge.
    pub fn sign_out(&self) -> Result<SignOutOutcome, AccountGuardError> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref path) = self.identity_file {
            if let Err(err) = fs::remove_file(path) {
                if err.kind() != io::ErrorKind::NotFound {
                    return Err(AccountGuardError::Io(err.to_string()));
                }
            }
        }
        if let Some(ref cookie_path) = self.ephemeral_cookie_file {
            let _ = fs::remove_file(cookie_path);
        }
        let previous_account_id = guard.active.take().map(|mut prev| {
            zeroize_string(&mut prev.cookie_header);
            zeroize_string(&mut prev.sapisid);
            prev.account_id
        });
        guard.session_epoch = guard.session_epoch.saturating_add(1);
        Ok(SignOutOutcome {
            previous_account_id,
            session_epoch: guard.session_epoch,
            purge_offline_vault: true,
            halt_playback: true,
        })
    }
}

/// Atomically deletes all `.seao` and temporary staging files inside `offline_dir`.
pub fn purge_offline_seao_files(offline_dir: &Path) -> io::Result<usize> {
    if !offline_dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in fs::read_dir(offline_dir)? {
        let path = entry?.path();
        let is_vault = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("seao") || ext.eq_ignore_ascii_case("tmp"));
        if path.is_file() && is_vault {
            fs::remove_file(&path)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Parses an InnerTube `account_menu` JSON response into a [`VerifiedAccountProfile`].
pub fn parse_innertube_account_menu(
    menu: &Value,
    fallback_authuser: &str,
    fallback_page_id: Option<&str>,
) -> Result<VerifiedAccountProfile, AccountGuardError> {
    let (raw_name, avatar_url) = account_identity(menu);
    let display_name = sanitize_non_empty_token(&raw_name, 140)
        .ok_or_else(|| AccountGuardError::VerificationFailed("empty verified accountName".into()))?;
    let channel_id = account_channel_id(menu);
    let mut plan = classify_plan(menu);
    if plan == SubscriptionPlan::Unknown {
        let lower = menu.to_string().to_ascii_lowercase();
        if ["paid_memberships", "premium/benefits", "premium/manage", "de_cancellation"].iter().any(|n| lower.contains(n)) {
            plan = SubscriptionPlan::Premium;
        } else if ["musicpremium", "spunlimited", "premium/offers"].iter().any(|n| lower.contains(n)) {
            plan = SubscriptionPlan::Free;
        }
    }
    let account_id = channel_id.clone().unwrap_or_else(|| {
        format!("ytm:{}:{}:{}", fallback_authuser.trim(), fallback_page_id.unwrap_or("default"), display_name)
    });
    Ok(VerifiedAccountProfile { account_id, display_name, avatar_url, channel_id, plan })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_candidate(sapisid: &str, suffix: &str, authuser: &str) -> CandidateCredentials {
        CandidateCredentials {
            cookie_header: format!("SID=sid_{suffix}; SAPISID={sapisid}; __Secure-3PSID=sec_{suffix}"),
            sapisid: None,
            authuser: authuser.into(),
            page_id: None,
            cookie_scope_version: 1,
        }
    }

    fn verified_profile(account_id: &str, name: &str) -> VerifiedAccountProfile {
        VerifiedAccountProfile {
            account_id: account_id.into(),
            display_name: name.into(),
            avatar_url: Some("https://lh3.googleusercontent.com/a/avatar".into()),
            channel_id: Some("UC1234567890123456789012".into()),
            plan: SubscriptionPlan::Premium,
        }
    }

    #[test]
    fn failed_login_from_signed_out_rolls_back_without_writing_identity_or_rotating_epoch() {
        let dir = std::env::temp_dir().join(format!("seaow_acct_guard_fail_init_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let guard = AccountSessionGuard::open(&dir).unwrap();
        let err = guard.verify_and_commit(sample_candidate("sap_bad", "1", "0"), |_| Err("http_401".into())).unwrap_err();
        assert_eq!(err, AccountGuardError::VerificationFailed("http_401".into()));
        assert_eq!(guard.session_epoch(), 0);
        assert!(guard.active_identity().is_none());
        assert!(!dir.join("identity.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_account_refresh_preserves_seao_vault_while_failed_refresh_rolls_back() {
        let dir = std::env::temp_dir().join(format!("seaow_acct_guard_refresh_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let offline_dir = dir.join("offline");
        fs::create_dir_all(&offline_dir).unwrap();
        let seao_track = offline_dir.join("track_01.seao");
        fs::write(&seao_track, b"encrypted-seao-payload").unwrap();

        let guard = AccountSessionGuard::open(&dir).unwrap();
        let first = guard.verify_and_commit(sample_candidate("sap_alice_v1", "v1", "0"), |_| {
            Ok(verified_profile("UC_alice_account_00000001", "Alice Martin"))
        }).unwrap();
        assert_eq!(first.transition, AccountTransitionKind::InitialSignIn);
        let alice_key = guard.derive_offline_vault_key().unwrap();
        let disk_before = fs::read(dir.join("identity.json")).unwrap();

        assert!(guard.verify_and_commit(sample_candidate("sap_bad", "x", "0"), |_| Err("timeout".into())).is_err());
        assert_eq!(guard.session_epoch(), 1);
        assert_eq!(fs::read(dir.join("identity.json")).unwrap(), disk_before);
        assert!(seao_track.exists());

        let refreshed = guard.verify_and_commit(sample_candidate("sap_alice_v2", "v2", "0"), |_| {
            Ok(verified_profile("UC_alice_account_00000001", "Alice Martin"))
        }).unwrap();
        assert_eq!(refreshed.transition, AccountTransitionKind::SameAccountRefresh);
        assert!(!refreshed.purge_offline_vault);
        assert_eq!(guard.derive_offline_vault_key().unwrap(), alice_key);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn different_account_switch_and_logout_rotate_epoch_and_purge_seao() {
        let dir = std::env::temp_dir().join(format!("seaow_acct_guard_switch_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let offline_dir = dir.join("offline");
        fs::create_dir_all(&offline_dir).unwrap();
        fs::write(offline_dir.join("alice.seao"), b"alice").unwrap();

        let guard = AccountSessionGuard::open(&dir).unwrap();
        guard.verify_and_commit(sample_candidate("sap_a", "a", "0"), |_| Ok(verified_profile("UC_alice_0001", "Alice"))).unwrap();
        let key_a = guard.derive_offline_vault_key().unwrap();
        let acct_a = guard.derive_account_id_vault_key().unwrap();

        let sw = guard.verify_and_commit(sample_candidate("sap_b", "b", "1"), |_| Ok(verified_profile("UC_bob_000002", "Bob"))).unwrap();
        assert_eq!(sw.session_epoch, 2);
        assert!(sw.purge_offline_vault && sw.halt_playback);
        assert_ne!(key_a, guard.derive_offline_vault_key().unwrap());
        assert_ne!(acct_a, guard.derive_account_id_vault_key().unwrap());
        assert_eq!(purge_offline_seao_files(&offline_dir).unwrap(), 1);

        let inflight = guard.stage_candidate(sample_candidate("sap_b2", "b2", "1")).unwrap();
        let logout = guard.sign_out().unwrap();
        assert_eq!(logout.session_epoch, 3);
        assert!(guard.active_identity().is_none() && guard.derive_offline_vault_key().is_none());
        assert_eq!(
            guard.commit_staged(inflight, verified_profile("UC_bob_000002", "Bob")).unwrap_err(),
            AccountGuardError::StaleEpoch { expected: 2, actual: 3 }
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_v1_identity_migrates_with_exact_v1_hkdf_salt_and_upgrades_cleanly() {
        let dir = std::env::temp_dir().join(format!("seaow_acct_guard_v1_mig_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let master = [0x42u8; 32];
        fs::write(dir.join("master.key"), master).unwrap();
        fs::write(
            dir.join("identity.json"),
            json!({"authuser":"2","page_id":"brand-1045","cookie_header":"SID=s; SAPISID=sap","sapisid":"sap","cookie_scope_version":0,"name":"Aurélien Closson"}).to_string(),
        ).unwrap();

        let guard = AccountSessionGuard::open(&dir).unwrap();
        let hk = Hkdf::<Sha256>::new(Some(b"SEAOW-OFFLINE-ACCOUNT-V2:2:brand-1045"), &master);
        let mut expected = [0u8; 32];
        hk.expand(b"seaow-music-offline-account-key-v2", &mut expected).unwrap();
        assert_eq!(guard.derive_offline_vault_key().unwrap(), expected);

        let upgraded = guard.verify_and_commit(
            CandidateCredentials { cookie_header: "SID=s; SAPISID=sap".into(), sapisid: None, authuser: "2".into(), page_id: Some("brand-1045".into()), cookie_scope_version: 1 },
            |_| Ok(verified_profile("UC1234567890123456789012", "Aurélien Closson")),
        ).unwrap();
        assert_eq!(upgraded.transition, AccountTransitionKind::SameAccountRefresh);
        assert!(!upgraded.purge_offline_vault);
        assert_eq!(guard.derive_offline_vault_key().unwrap(), expected);
        let persisted: PersistedAccountIdentity = serde_json::from_str(&fs::read_to_string(dir.join("identity.json")).unwrap()).unwrap();
        assert_eq!(persisted.account_id, "UC1234567890123456789012");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn innertube_account_menu_parser_verifies_header_and_plan() {
        let menu = json!({
            "actions": [{ "openPopupAction": { "popup": { "multiPageMenuRenderer": {
                "header": { "activeAccountHeaderRenderer": {
                    "accountName": { "runs": [{ "text": "Aurélien" }] },
                    "channelId": "UCabcdefghijklmnopqrstuv",
                    "accountPhoto": { "thumbnails": [{ "url": "https://yt3.ggpht.com/avatar=s108" }] }
                }},
                "sections": [{ "url": "https://www.youtube.com/paid_memberships" }]
            }}}}]
        });
        let p = parse_innertube_account_menu(&menu, "0", None).unwrap();
        assert_eq!((p.account_id.as_str(), p.display_name.as_str(), p.plan), ("UCabcdefghijklmnopqrstuv", "Aurélien", SubscriptionPlan::Premium));
        assert!(parse_innertube_account_menu(&json!({ "unauthenticated": true }), "0", None).is_err());
    }
}
