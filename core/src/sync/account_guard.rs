//! Atomic account session identity guard and `.seao` offline vault epoch controller.
//!
//! Enforces `docs/architecture.md` Section 3 across Native Desktop and Native Android (`UniFFI`):
//! candidate credentials stage in memory only (`StagedVerification`) without writing `identity.json`
//! or rotating `session_epoch` until verification passes; failed logins roll back atomically;
//! same-account refreshes preserve `.seao` vaults; different-account switches and `sign_out()`
//! rotate `session_epoch` and signal `.seao` purge.

use std::{fs, future::Future, io, path::{Path, PathBuf}, sync::Mutex};

use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Sha256;

use crate::library::fs_secure;

/// Maximum permitted length for raw HTTP `Cookie` headers (64 KiB).
pub const MAX_COOKIE_HEADER_BYTES: usize = 65_536;
const OFFLINE_KEY_INFO: &[u8] = b"seaow-music-offline-account-key-v2";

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
    let mut fallback = None;
    for part in cookie_header.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if !val.is_empty() && !val.bytes().any(|b| b.is_ascii_control()) {
                if key == "SAPISID" {
                    return Some(val.to_owned());
                }
                if key == "__Secure-3PAPISID"
                    || (fallback.is_none() && (key == "__Secure-1PAPISID" || key == "APISID"))
                {
                    fallback = Some(val.to_owned());
                }
            }
        }
    }
    fallback
}

/// Validates that a cookie header is non-empty, within 64 KiB, and free of control/CRLF injection.
pub fn is_valid_cookie_header(cookie_header: &str) -> bool {
    !cookie_header.is_empty()
        && cookie_header.len() <= MAX_COOKIE_HEADER_BYTES
        && !cookie_header.bytes().any(|b| b.is_ascii_control())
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
    getrandom::fill(&mut key)
        .map_err(|_| AccountGuardError::Io("CSPRNG unavailable for master.key".into()))?;
    fs_secure::write_private_atomic(path, &key)
        .map_err(|e| AccountGuardError::Io(e.to_string()))?;
    Ok(key)
}

fn sanitize_non_empty_token(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed: String = cleaned.trim().chars().take(max_chars).collect();
    let final_str = trimmed.trim();
    (!final_str.is_empty()).then(|| final_str.to_owned())
}

impl AccountSessionGuard {
    /// Opens an [`AccountSessionGuard`] backed by `<data_dir>/identity.json` and `<data_dir>/master.key`
    /// with strict `0700` directory and `0600` file permissions.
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
            if let Ok(saved) = serde_json::from_str::<PersistedAccountIdentity>(&raw) {
                if !saved.account_id.trim().is_empty()
                    && !saved.display_name.trim().is_empty()
                    && is_valid_cookie_header(&saved.cookie_header)
                    && !saved.sapisid.trim().is_empty()
                {
                    active = Some(saved);
                    session_epoch = 1;
                }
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

    /// Returns the current monotonic `session_epoch`.
    pub fn session_epoch(&self) -> u64 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).session_epoch
    }

    /// Returns a snapshot of the currently committed verified account session, if signed in.
    pub fn active_identity(&self) -> Option<PersistedAccountIdentity> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).active.clone()
    }

    /// Path to `identity.json` if backed by persistent storage.
    pub fn identity_file(&self) -> Option<&Path> {
        self.identity_file.as_deref()
    }

    /// Derives the account-bound 256-bit `.seao` v2 offline key via `HKDF-SHA256` from `master.key`
    /// and the active verified `account_id`. Returns `None` when signed out or on `Free` tier.
    pub fn derive_offline_vault_key(&self) -> Option<[u8; 32]> {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let active = guard.active.as_ref()?;
        if active.plan == SubscriptionPlan::Free {
            return None;
        }
        let salt = format!("SEAOW-OFFLINE-ACCOUNT-V2:{}", active.account_id);
        let hk = Hkdf::<Sha256>::new(Some(salt.as_bytes()), &self.master_key);
        let mut okm = [0u8; 32];
        hk.expand(OFFLINE_KEY_INFO, &mut okm).ok()?;
        Some(okm)
    }

    /// Validates and stages candidate credentials strictly in memory without writing `identity.json`
    /// or mutating `session_epoch`.
    pub fn stage_candidate(&self, candidate: CandidateCredentials) -> Result<StagedVerification, AccountGuardError> {
        let cookie_header = candidate.cookie_header.trim().to_owned();
        if !is_valid_cookie_header(&cookie_header) {
            return Err(AccountGuardError::InvalidCredentials("malformed or empty cookie header".into()));
        }
        let sapisid = candidate
            .sapisid
            .and_then(|s| sanitize_non_empty_token(&s, 256))
            .or_else(|| extract_sapisid_from_cookie_header(&cookie_header))
            .ok_or_else(|| AccountGuardError::InvalidCredentials("missing SAPISID cookie".into()))?;
        let authuser = sanitize_non_empty_token(&candidate.authuser, 16).unwrap_or_else(|| "0".to_owned());
        let page_id = candidate
            .page_id
            .and_then(|p| sanitize_non_empty_token(&p, 128))
            .filter(|p| p != "none");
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
            Some(prev) if prev.account_id == account_id => {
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
        guard.active = Some(next_identity.clone());
        guard.session_epoch = next_epoch;

        Ok(AccountCommitOutcome {
            identity: next_identity,
            session_epoch: next_epoch,
            transition,
            purge_offline_vault,
            halt_playback,
        })
    }

    /// Runs synchronous credential verification against staged credentials, committing on `Ok` and
    /// atomically rolling back (leaving `identity.json`, `session_epoch`, and `.seao` untouched) on `Err`.
    pub fn verify_and_commit<F>(&self, candidate: CandidateCredentials, verifier: F) -> Result<AccountCommitOutcome, AccountGuardError>
    where
        F: FnOnce(&StagedVerification) -> Result<VerifiedAccountProfile, String>,
    {
        let staged = self.stage_candidate(candidate)?;
        let profile = verifier(&staged).map_err(AccountGuardError::VerificationFailed)?;
        self.commit_staged(staged, profile)
    }

    /// Async counterpart to [`Self::verify_and_commit`] for network-backed `account_menu` checks.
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

    /// Signs out atomically: deletes `identity.json`, clears active session state, increments
    /// `session_epoch` (invalidating any in-flight refresh), and signals `.seao` vault purge.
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
        let previous_account_id = guard.active.take().map(|a| a.account_id);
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
    fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        match v {
            Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|x| find_key(x, key))),
            Value::Array(a) => a.iter().find_map(|x| find_key(x, key)),
            _ => None,
        }
    }
    let header = find_key(menu, "activeAccountHeaderRenderer")
        .ok_or_else(|| AccountGuardError::VerificationFailed("missing activeAccountHeaderRenderer".into()))?;
    let raw_name = header.pointer("/accountName/runs/0/text").and_then(Value::as_str).unwrap_or("");
    let display_name = sanitize_non_empty_token(raw_name, 140)
        .ok_or_else(|| AccountGuardError::VerificationFailed("empty verified accountName".into()))?;
    let avatar_url = header
        .pointer("/accountPhoto/thumbnails")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://"))
        .map(str::to_owned);
    let channel_id = header
        .get("channelId")
        .or_else(|| header.pointer("/navigationEndpoint/browseEndpoint/browseId"))
        .and_then(Value::as_str)
        .filter(|id| id.len() == 24 && id.starts_with("UC"))
        .map(str::to_owned);
    let lower = menu.to_string().to_ascii_lowercase();
    let plan = if ["paid_memberships", "premium/benefits", "premium/manage", "de_cancellation"]
        .iter()
        .any(|n| lower.contains(n))
    {
        SubscriptionPlan::Premium
    } else if ["musicpremium", "spunlimited", "premium/offers"].iter().any(|n| lower.contains(n)) {
        SubscriptionPlan::Free
    } else {
        SubscriptionPlan::Unknown
    };
    let account_id = channel_id.clone().unwrap_or_else(|| {
        format!("ytm:{}:{}:{}", fallback_authuser.trim(), fallback_page_id.unwrap_or("default"), display_name)
    });
    Ok(VerifiedAccountProfile { account_id, display_name, avatar_url, channel_id, plan })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_candidate(sapisid: &str, token_suffix: &str) -> CandidateCredentials {
        CandidateCredentials {
            cookie_header: format!("SID=sid_{token_suffix}; SAPISID={sapisid}; __Secure-3PSID=sec_{token_suffix}"),
            sapisid: None,
            authuser: "0".into(),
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
        assert_eq!(guard.session_epoch(), 0);
        assert!(guard.active_identity().is_none());

        let err = guard
            .verify_and_commit(sample_candidate("sap_bad", "1"), |_staged| {
                Err("http_401_unauthenticated".into())
            })
            .unwrap_err();
        assert_eq!(err, AccountGuardError::VerificationFailed("http_401_unauthenticated".into()));
        assert_eq!(guard.session_epoch(), 0);
        assert!(guard.active_identity().is_none());
        assert!(!dir.join("identity.json").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_account_refresh_preserves_seao_vault_and_session_epoch_while_failed_refresh_rolls_back() {
        let dir = std::env::temp_dir().join(format!("seaow_acct_guard_refresh_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let offline_dir = dir.join("offline");
        fs::create_dir_all(&offline_dir).unwrap();
        let seao_track = offline_dir.join("track_01.seao");
        fs::write(&seao_track, b"encrypted-seao-payload").unwrap();

        let guard = AccountSessionGuard::open(&dir).unwrap();

        // 1. Initial verified login for Alice
        let first = guard
            .verify_and_commit(sample_candidate("sap_alice_v1", "v1"), |_| {
                Ok(verified_profile("UC_alice_account_00000001", "Alice Martin"))
            })
            .unwrap();
        assert_eq!(first.transition, AccountTransitionKind::InitialSignIn);
        assert_eq!(first.session_epoch, 1);
        assert!(!first.purge_offline_vault);
        let alice_vault_key = guard.derive_offline_vault_key().unwrap();
        let disk_after_first = fs::read(dir.join("identity.json")).unwrap();

        // 2. Failed login/refresh attempt for another unverified cookie must roll back atomically!
        let fail_res = guard.verify_and_commit(sample_candidate("sap_intruder", "bad"), |_| {
            Err("account_menu_network_timeout".into())
        });
        assert!(matches!(fail_res, Err(AccountGuardError::VerificationFailed(_))));
        assert_eq!(guard.session_epoch(), 1);
        assert_eq!(guard.active_identity().unwrap().sapisid, "sap_alice_v1");
        assert_eq!(fs::read(dir.join("identity.json")).unwrap(), disk_after_first);
        assert!(seao_track.exists(), ".seao vault must remain intact on failed verification");

        // 3. Same-account cookie refresh for Alice preserves session_epoch, vault key, and .seao files!
        let refreshed = guard
            .verify_and_commit(sample_candidate("sap_alice_v2", "v2"), |_| {
                Ok(verified_profile("UC_alice_account_00000001", "Alice Martin"))
            })
            .unwrap();
        assert_eq!(refreshed.transition, AccountTransitionKind::SameAccountRefresh);
        assert_eq!(refreshed.session_epoch, 1);
        assert!(!refreshed.purge_offline_vault);
        assert!(!refreshed.halt_playback);
        assert_eq!(guard.active_identity().unwrap().sapisid, "sap_alice_v2");
        assert_eq!(guard.derive_offline_vault_key().unwrap(), alice_vault_key);
        assert!(seao_track.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn different_account_switch_and_logout_rotate_session_epoch_and_trigger_seao_purge() {
        let dir = std::env::temp_dir().join(format!("seaow_acct_guard_switch_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let offline_dir = dir.join("offline");
        fs::create_dir_all(&offline_dir).unwrap();
        let seao_a = offline_dir.join("alice_song.seao");
        fs::write(&seao_a, b"alice-encrypted-seao").unwrap();

        let guard = AccountSessionGuard::open(&dir).unwrap();
        let login_a = guard
            .verify_and_commit(sample_candidate("sap_alice", "a"), |_| {
                Ok(verified_profile("UC_alice_account_00000001", "Alice"))
            })
            .unwrap();
        assert_eq!(login_a.session_epoch, 1);
        let key_a = guard.derive_offline_vault_key().unwrap();

        // Switch to verified account Bob -> must increment session_epoch to 2 and signal .seao purge!
        let switch_b = guard
            .verify_and_commit(sample_candidate("sap_bob", "b"), |_| {
                Ok(verified_profile("UC_bob_account_0000000002", "Bob"))
            })
            .unwrap();
        assert_eq!(
            switch_b.transition,
            AccountTransitionKind::AccountSwitched {
                previous_account_id: "UC_alice_account_00000001".into()
            }
        );
        assert_eq!(switch_b.session_epoch, 2);
        assert!(switch_b.purge_offline_vault);
        assert!(switch_b.halt_playback);
        let key_b = guard.derive_offline_vault_key().unwrap();
        assert_ne!(key_a, key_b, "derived .seao HKDF key must rotate across account_id");

        if switch_b.purge_offline_vault {
            assert_eq!(purge_offline_seao_files(&offline_dir).unwrap(), 1);
        }
        assert!(!seao_a.exists());

        // Write Bob's .seao download, then test concurrent stale-epoch rejection + explicit logout!
        let seao_b = offline_dir.join("bob_song.seao");
        fs::write(&seao_b, b"bob-encrypted-seao").unwrap();
        let in_flight_staged = guard.stage_candidate(sample_candidate("sap_bob_refresh", "b2")).unwrap();

        let logout = guard.sign_out().unwrap();
        assert_eq!(logout.previous_account_id.as_deref(), Some("UC_bob_account_0000000002"));
        assert_eq!(logout.session_epoch, 3);
        assert!(logout.purge_offline_vault);
        assert!(logout.halt_playback);
        assert!(guard.active_identity().is_none());
        assert!(guard.derive_offline_vault_key().is_none());
        assert!(!dir.join("identity.json").exists());

        if logout.purge_offline_vault {
            assert_eq!(purge_offline_seao_files(&offline_dir).unwrap(), 1);
        }
        assert!(!seao_b.exists());

        // Stale in-flight refresh captured before logout must be rejected without resurrecting identity.json!
        let stale_err = guard
            .commit_staged(in_flight_staged, verified_profile("UC_bob_account_0000000002", "Bob"))
            .unwrap_err();
        assert_eq!(stale_err, AccountGuardError::StaleEpoch { expected: 2, actual: 3 });
        assert!(!dir.join("identity.json").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn innertube_account_menu_parser_verifies_header_and_subscription_plan() {
        let menu = json!({
            "actions": [{
                "openPopupAction": {
                    "popup": {
                        "multiPageMenuRenderer": {
                            "header": {
                                "activeAccountHeaderRenderer": {
                                    "accountName": { "runs": [{ "text": "Aurélien" }] },
                                    "channelId": "UCabcdefghijklmnopqrstuv",
                                    "accountPhoto": {
                                        "thumbnails": [{ "url": "https://yt3.ggpht.com/avatar=s108" }]
                                    }
                                }
                            },
                            "sections": [{ "url": "https://www.youtube.com/paid_memberships" }]
                        }
                    }
                }
            }]
        });
        let profile = parse_innertube_account_menu(&menu, "0", None).unwrap();
        assert_eq!(profile.account_id, "UCabcdefghijklmnopqrstuv");
        assert_eq!(profile.display_name, "Aurélien");
        assert_eq!(profile.plan, SubscriptionPlan::Premium);

        assert!(parse_innertube_account_menu(&json!({ "unauthenticated": true }), "0", None).is_err());
    }
}
