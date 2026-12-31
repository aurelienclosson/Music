//! Thread-safe [`AuthStore`] managing live YouTube Music InnerTube session verification,
//! Google Account full-name (`Prénom Nom`) resolution, v1.0.x `identity.json` migration,
//! `SAPISIDHASH` header signing, and atomic sign-out/account-switch event dispatch.
//!
//! Enforces these invariants:
//! - Candidate cookies are verified live against `account/account_menu` and `account/accounts_list`
//!   before `identity.json` or `session_epoch` is mutated.
//! - Failed verifications leave prior sessions and `.seao` offline vaults intact.
//! - Account switches and `sign_out()` scrub in-memory credentials, increment `session_epoch`,
//!   and invoke registered cleanup/purge callbacks.

use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{header, Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::library::paths;
use crate::sync::account_guard::{
    purge_offline_seao_files, AccountCommitOutcome, AccountGuardError, AccountSessionGuard,
    AccountTransitionKind, CandidateCredentials, SignOutOutcome, SubscriptionPlan,
    VerifiedAccountProfile,
};

use super::profile::{
    account_channel_id, account_handle, account_identity, classify_plan,
    resolve_verified_display_name,
};
use super::sapisid::{
    build_sapisidhash_now, zeroize_string, SignedAuthHeaders, YOUTUBE_MUSIC_ORIGIN,
};

/// Browser User-Agent matching `apps/desktop/shell` InnerTube `WEB_REMIX` calls.
pub const YTM_WEB_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0";

/// Base URL for YouTube Music InnerTube v1 JSON endpoints.
pub const YTM_API_BASE: &str = "https://music.youtube.com/youtubei/v1";

/// Errors produced by [`AuthStore`] during cookie verification, session refresh, or playback checks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("Please sign in to continue.")]
    SignInRequired,
    #[error("A YouTube Music Premium subscription is required.")]
    PremiumRequired,
    #[error("Unable to verify your account details. Please sign in again.")]
    InvalidCredentials(String),
    #[error("Your session has expired. Please sign in again.")]
    AuthRejected,
    #[error("Unable to verify your account right now. Check your internet connection.")]
    Network(String),
    #[error("{0}")]
    Guard(#[from] AccountGuardError),
}

/// Immutable snapshot of the verified authentication state exposed to UI and native bridges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthSnapshot {
    pub signed_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    pub full_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    pub plan: SubscriptionPlan,
    pub authuser: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    pub cookie_header: String,
    pub session_epoch: u64,
}

impl Default for AuthSnapshot {
    fn default() -> Self {
        Self {
            signed_in: false,
            account_id: None,
            full_name: String::new(),
            handle: None,
            avatar_url: None,
            channel_id: None,
            plan: SubscriptionPlan::Unknown,
            authuser: "0".to_owned(),
            page_id: None,
            cookie_header: String::new(),
            session_epoch: 0,
        }
    }
}

/// Lifecycle events emitted by [`AuthStore`] so offline vaults, caches, and players react cleanly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthSessionEvent {
    SignedIn {
        account_id: String,
        session_epoch: u64,
    },
    Refreshed {
        account_id: String,
        session_epoch: u64,
    },
    AccountSwitched {
        previous_account_id: String,
        next_account_id: String,
        session_epoch: u64,
        purge_offline_vault: bool,
        halt_playback: bool,
    },
    SignedOut {
        previous_account_id: Option<String>,
        session_epoch: u64,
        purge_offline_vault: bool,
        halt_playback: bool,
    },
}

/// Callback signature for listeners subscribing to [`AuthSessionEvent`] transitions.
pub type SessionEventCallback = Arc<dyn Fn(AuthSessionEvent) + Send + Sync>;

/// Result of a verified cookie commit containing both the new [`AuthSnapshot`] and guard outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthCommitResult {
    pub snapshot: AuthSnapshot,
    pub outcome: AccountCommitOutcome,
}

#[derive(Debug, Default)]
struct SessionExtra {
    handle: Option<String>,
}

/// Thread-safe YouTube Music authentication store shared across Desktop and Android native layers.
pub struct AuthStore {
    guard: AccountSessionGuard,
    http: Client,
    refresh_lock: tokio::sync::Mutex<()>,
    extra: Mutex<SessionExtra>,
    listeners: Mutex<Vec<SessionEventCallback>>,
}

impl Drop for AuthStore {
    fn drop(&mut self) {
        if let Ok(mut extra) = self.extra.lock() {
            if let Some(ref mut handle) = extra.handle {
                zeroize_string(handle);
            }
            extra.handle = None;
        }
    }
}

fn build_auth_http_client() -> Client {
    Client::builder()
        .user_agent(YTM_WEB_USER_AGENT)
        .https_only(true)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .tcp_nodelay(true)
        .tcp_keepalive(Duration::from_secs(60))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(6)
        .http2_adaptive_window(true)
        .http2_keep_alive_interval(Duration::from_secs(15))
        .http2_keep_alive_timeout(Duration::from_secs(5))
        .http2_keep_alive_while_idle(true)
        .gzip(true)
        .brotli(true)
        .zstd(true)
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .build()
        .unwrap_or_else(|_| Client::new())
}

fn utc_client_version() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(1_767_225_600);
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("1.{year:04}{m:02}{d:02}.01.00")
}

fn is_transient_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::INTERNAL_SERVER_ERROR
            | StatusCode::BAD_GATEWAY
            | StatusCode::SERVICE_UNAVAILABLE
            | StatusCode::GATEWAY_TIMEOUT
            | StatusCode::TOO_MANY_REQUESTS
    )
}

fn is_transient_reqwest_error(err: &reqwest::Error) -> bool {
    let lower = err.to_string().to_ascii_lowercase();
    err.is_timeout()
        || err.is_connect()
        || lower.contains("connection reset")
        || lower.contains("connection closed")
        || lower.contains("broken pipe")
}

impl AuthStore {
    /// Opens an [`AuthStore`] backed by `<data_dir>/identity.json` and `<data_dir>/master.key`.
    /// Reads both v1.0.x snake_case `SavedIdentity` and camelCase `PersistedAccountIdentity`.
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Arc<Self>, AuthError> {
        let guard = AccountSessionGuard::open(data_dir)?;
        Ok(Arc::new(Self {
            guard,
            http: build_auth_http_client(),
            refresh_lock: tokio::sync::Mutex::new(()),
            extra: Mutex::new(SessionExtra::default()),
            listeners: Mutex::new(Vec::new()),
        }))
    }

    /// Opens an [`AuthStore`] rooted at the v1.0.x Desktop `local_dir` (`Seaow/<channel>`).
    pub fn open_desktop_local(channel_folder: &str) -> Result<Arc<Self>, AuthError> {
        let dir = paths::desktop_local_dir_for_channel(channel_folder).ok_or_else(|| {
            AuthError::Guard(AccountGuardError::Io("local application data directory unavailable".into()))
        })?;
        Self::open(dir)
    }

    /// Creates an ephemeral in-memory [`AuthStore`] for headless tests.
    pub fn in_memory() -> Arc<Self> {
        Arc::new(Self {
            guard: AccountSessionGuard::in_memory(),
            http: build_auth_http_client(),
            refresh_lock: tokio::sync::Mutex::new(()),
            extra: Mutex::new(SessionExtra::default()),
            listeners: Mutex::new(Vec::new()),
        })
    }

    /// Subscribes a listener invoked on sign-in, refresh, account switch, and sign-out events.
    pub fn on_session_event(&self, callback: SessionEventCallback) {
        self.listeners.lock().unwrap_or_else(|e| e.into_inner()).push(callback);
    }

    fn emit_event(&self, event: AuthSessionEvent) {
        let callbacks = self.listeners.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for cb in callbacks {
            cb(event.clone());
        }
    }

    pub fn session_epoch(&self) -> u64 {
        self.guard.session_epoch()
    }

    pub fn is_signed_in(&self) -> bool {
        self.guard.active_identity().is_some()
    }

    pub fn authuser(&self) -> String {
        self.guard
            .active_identity()
            .map(|id| id.authuser)
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| "0".to_owned())
    }

    pub fn page_id(&self) -> Option<String> {
        self.guard.active_identity().and_then(|id| id.page_id)
    }

    /// Returns a thread-safe [`AuthSnapshot`] of the active session.
    pub fn snapshot(&self) -> AuthSnapshot {
        let epoch = self.guard.session_epoch();
        let handle = self.extra.lock().unwrap_or_else(|e| e.into_inner()).handle.clone();
        match self.guard.active_identity() {
            Some(id) => AuthSnapshot {
                signed_in: true,
                account_id: Some(id.account_id),
                full_name: id.display_name,
                handle,
                avatar_url: id.avatar_url,
                channel_id: id.channel_id,
                plan: id.plan,
                authuser: id.authuser,
                page_id: id.page_id,
                cookie_header: id.cookie_header,
                session_epoch: epoch,
            },
            None => AuthSnapshot { session_epoch: epoch, ..AuthSnapshot::default() },
        }
    }

    /// Generates fresh `SAPISIDHASH`-signed [`SignedAuthHeaders`] for InnerTube HTTP/2 requests.
    pub fn request_headers(&self) -> Option<SignedAuthHeaders> {
        let active = self.guard.active_identity()?;
        if active.sapisid.is_empty() || active.cookie_header.is_empty() {
            return None;
        }
        Some(SignedAuthHeaders {
            cookie: active.cookie_header,
            authorization: build_sapisidhash_now(&active.sapisid),
            authuser: if active.authuser.is_empty() { "0".to_owned() } else { active.authuser },
            page_id: active.page_id,
        })
    }

    /// Enforces Seaow Music's playback gate (signed-in and not on `Free` tier).
    pub fn check_playback(&self) -> Result<(), AuthError> {
        match self.guard.active_identity() {
            None => Err(AuthError::SignInRequired),
            Some(id) if id.plan == SubscriptionPlan::Free => Err(AuthError::PremiumRequired),
            Some(_) => Ok(()),
        }
    }

    /// Derives the v1.0.x-compatible 256-bit `.seao` v2 offline vault key via HKDF-SHA256.
    pub fn derive_offline_vault_key(&self) -> Option<[u8; 32]> {
        self.guard.derive_offline_vault_key()
    }

    async fn call_innertube(
        &self,
        endpoint: &str,
        mut body: Value,
        headers: &SignedAuthHeaders,
    ) -> Result<Value, String> {
        body["context"] = json!({
            "client": { "clientName": "WEB_REMIX", "clientVersion": utc_client_version(), "hl": "en", "gl": "US" }
        });
        let url = format!("{YTM_API_BASE}/{endpoint}?prettyPrint=false");
        for attempt in 0..=2usize {
            let mut req = self
                .http
                .post(&url)
                .header(header::ORIGIN, YOUTUBE_MUSIC_ORIGIN)
                .header(header::REFERER, format!("{YOUTUBE_MUSIC_ORIGIN}/"))
                .header("X-Origin", YOUTUBE_MUSIC_ORIGIN)
                .header("X-YouTube-Client-Name", "67")
                .header(header::COOKIE, &headers.cookie)
                .header(header::AUTHORIZATION, &headers.authorization)
                .header("X-Goog-AuthUser", &headers.authuser)
                .json(&body);
            if let Some(ref pid) = headers.page_id {
                req = req.header("X-Goog-PageId", pid);
            }
            match req.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if is_transient_status(status) && attempt < 2 {
                        tokio::time::sleep(Duration::from_millis(200 * (1 << attempt))).await;
                        continue;
                    }
                    if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                        return Err("auth_required".to_owned());
                    }
                    if !status.is_success() {
                        return Err(format!("http_{}", status.as_u16()));
                    }
                    return resp.json::<Value>().await.map_err(|e| format!("unreadable: {}", e.without_url()));
                }
                Err(err) if is_transient_reqwest_error(&err) && attempt < 2 => {
                    tokio::time::sleep(Duration::from_millis(200 * (1 << attempt))).await;
                }
                Err(err) => return Err(format!("network: {}", err.without_url())),
            }
        }
        Err("network".to_owned())
    }

    /// Stages candidate cookies, verifies them live against `account/account_menu` +
    /// `account/accounts_list`, resolves Google Account full name (`Prénom Nom`) and handle,
    /// commits atomically, and emits lifecycle events.
    pub async fn verify_and_commit_cookies(
        &self,
        cookie_header: String,
        authuser: Option<String>,
        page_id: Option<String>,
        cookie_scope_version: u32,
    ) -> Result<AuthCommitResult, AuthError> {
        self.verify_and_commit_cookies_with(
            cookie_header,
            authuser,
            page_id,
            cookie_scope_version,
            |hdrs| async move { self.call_innertube("account/account_menu", json!({}), &hdrs).await },
            |hdrs| async move {
                self.call_innertube("account/accounts_list", json!({ "callCircumstance": 2 }), &hdrs)
                    .await
            },
        )
        .await
    }

    /// Dependency-injected variant of [`Self::verify_and_commit_cookies`] for offline unit tests.
    pub async fn verify_and_commit_cookies_with<F, Fut, G, GFut>(
        &self,
        cookie_header: String,
        authuser: Option<String>,
        page_id: Option<String>,
        cookie_scope_version: u32,
        fetch_menu: F,
        fetch_accounts: G,
    ) -> Result<AuthCommitResult, AuthError>
    where
        F: FnOnce(SignedAuthHeaders) -> Fut,
        Fut: Future<Output = Result<Value, String>>,
        G: FnOnce(SignedAuthHeaders) -> GFut,
        GFut: Future<Output = Result<Value, String>>,
    {
        let _lock = self.refresh_lock.lock().await;
        let prior = self.guard.active_identity();
        let candidate = CandidateCredentials {
            cookie_header,
            sapisid: None,
            authuser: authuser.filter(|u| !u.trim().is_empty()).unwrap_or_else(|| "0".to_owned()),
            page_id,
            cookie_scope_version,
        };
        let staged = self.guard.stage_candidate(candidate).map_err(|err| match err {
            AccountGuardError::InvalidCredentials(msg) => AuthError::InvalidCredentials(msg),
            other => AuthError::Guard(other),
        })?;
        let probe_headers = SignedAuthHeaders {
            cookie: staged.cookie_header().to_owned(),
            authorization: build_sapisidhash_now(staged.sapisid()),
            authuser: staged.authuser().to_owned(),
            page_id: staged.page_id().map(str::to_owned),
        };

        let (menu_res, accounts_res) =
            tokio::join!(fetch_menu(probe_headers.clone()), fetch_accounts(probe_headers));
        let menu = match menu_res {
            Ok(v) => v,
            Err(err) if err == "auth_required" => return Err(AuthError::AuthRejected),
            Err(err) => return Err(AuthError::Network(err)),
        };

        let (menu_name, avatar_url) = account_identity(&menu);
        if menu_name.trim().is_empty() {
            return Err(AuthError::AuthRejected);
        }
        let channel_id = account_channel_id(&menu);
        let handle = account_handle(&menu);
        let plan = classify_plan(&menu);
        let preserve_prior = prior
            .as_ref()
            .filter(|p| {
                p.authuser == staged.authuser()
                    && p.page_id.as_deref() == staged.page_id()
                    && (p.channel_id.is_none() || p.channel_id == channel_id)
            })
            .map(|p| p.display_name.as_str());
        let full_name = resolve_verified_display_name(
            &menu_name,
            &menu,
            accounts_res.as_ref().map_err(String::as_str),
            preserve_prior,
        );
        let account_id = channel_id.clone().unwrap_or_else(|| {
            format!("ytm:{}:{}:{}", staged.authuser(), staged.page_id().unwrap_or("default"), menu_name)
        });
        let profile = VerifiedAccountProfile {
            account_id,
            display_name: full_name,
            avatar_url,
            channel_id,
            plan,
        };

        let outcome = self.guard.commit_staged(staged, profile)?;
        self.extra.lock().unwrap_or_else(|e| e.into_inner()).handle = handle;
        let snapshot = self.snapshot();
        let event = match &outcome.transition {
            AccountTransitionKind::InitialSignIn => AuthSessionEvent::SignedIn {
                account_id: outcome.identity.account_id.clone(),
                session_epoch: outcome.session_epoch,
            },
            AccountTransitionKind::SameAccountRefresh => AuthSessionEvent::Refreshed {
                account_id: outcome.identity.account_id.clone(),
                session_epoch: outcome.session_epoch,
            },
            AccountTransitionKind::AccountSwitched { previous_account_id } => {
                AuthSessionEvent::AccountSwitched {
                    previous_account_id: previous_account_id.clone(),
                    next_account_id: outcome.identity.account_id.clone(),
                    session_epoch: outcome.session_epoch,
                    purge_offline_vault: outcome.purge_offline_vault,
                    halt_playback: outcome.halt_playback,
                }
            }
        };
        self.emit_event(event);
        Ok(AuthCommitResult { snapshot, outcome })
    }

    /// Re-verifies the active session live against `account/account_menu` + `account/accounts_list`.
    /// Retries once after a brief delay on transient `401`/`403` or empty-header responses before
    /// invalidating the persisted session; preserves offline grace on network errors.
    pub async fn refresh_session(&self) -> Result<AuthSnapshot, AuthError> {
        let active = self.guard.active_identity().ok_or(AuthError::SignInRequired)?;
        for attempt in 0..=1u8 {
            let res = self
                .verify_and_commit_cookies_with(
                    active.cookie_header.clone(),
                    Some(active.authuser.clone()),
                    active.page_id.clone(),
                    active.cookie_scope_version,
                    |hdrs| async move { self.call_innertube("account/account_menu", json!({}), &hdrs).await },
                    |hdrs| async move {
                        self.call_innertube("account/accounts_list", json!({ "callCircumstance": 2 }), &hdrs)
                            .await
                    },
                )
                .await;
            match res {
                Ok(committed) => return Ok(committed.snapshot),
                Err(AuthError::AuthRejected) if attempt == 0 => {
                    log::warn!("session refresh received auth rejection on attempt 1; retrying once with fresh signature");
                    tokio::time::sleep(Duration::from_millis(450)).await;
                }
                Err(AuthError::AuthRejected) => {
                    log::warn!("session refresh rejected after retry; signing out cleanly");
                    let _ = self.sign_out();
                    return Err(AuthError::AuthRejected);
                }
                Err(AuthError::Network(err)) => {
                    log::warn!("session refresh unavailable ({err}); preserving offline session");
                    return Ok(self.snapshot());
                }
                Err(other) => return Err(other),
            }
        }
        Err(AuthError::AuthRejected)
    }

    /// Dependency-injected variant of [`Self::refresh_session`] for deterministic tests.
    pub async fn refresh_session_with<F, Fut, G, GFut>(
        &self,
        fetch_menu: F,
        fetch_accounts: G,
    ) -> Result<AuthSnapshot, AuthError>
    where
        F: FnOnce(SignedAuthHeaders) -> Fut,
        Fut: Future<Output = Result<Value, String>>,
        G: FnOnce(SignedAuthHeaders) -> GFut,
        GFut: Future<Output = Result<Value, String>>,
    {
        let active = self.guard.active_identity().ok_or(AuthError::SignInRequired)?;
        let res = self
            .verify_and_commit_cookies_with(
                active.cookie_header,
                Some(active.authuser),
                active.page_id,
                active.cookie_scope_version,
                fetch_menu,
                fetch_accounts,
            )
            .await;
        match res {
            Ok(committed) => Ok(committed.snapshot),
            Err(AuthError::AuthRejected) => {
                let _ = self.sign_out();
                Err(AuthError::AuthRejected)
            }
            Err(AuthError::Network(err)) => {
                log::warn!("session refresh unavailable ({err}); preserving offline session");
                Ok(self.snapshot())
            }
            Err(other) => Err(other),
        }
    }

    /// Signs out atomically: scrubs credentials from RAM, deletes `identity.json`, increments
    /// `session_epoch`, and invokes all registered [`SessionEventCallback`] listeners.
    pub fn sign_out(&self) -> Result<SignOutOutcome, AuthError> {
        let outcome = self.guard.sign_out()?;
        {
            let mut extra = self.extra.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref mut handle) = extra.handle {
                zeroize_string(handle);
            }
            extra.handle = None;
        }
        self.emit_event(AuthSessionEvent::SignedOut {
            previous_account_id: outcome.previous_account_id.clone(),
            session_epoch: outcome.session_epoch,
            purge_offline_vault: outcome.purge_offline_vault,
            halt_playback: outcome.halt_playback,
        });
        Ok(outcome)
    }

    /// Signs out atomically and purges all `.seao` / `.tmp` files inside `offline_dir`.
    pub fn sign_out_and_purge(&self, offline_dir: &Path) -> Result<(SignOutOutcome, usize), AuthError> {
        let outcome = self.sign_out()?;
        let removed = purge_offline_seao_files(offline_dir)
            .map_err(|e| AuthError::Guard(AccountGuardError::Io(e.to_string())))?;
        Ok((outcome, removed))
    }
}
