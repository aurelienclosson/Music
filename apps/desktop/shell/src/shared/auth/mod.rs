//! Signing in with a Google account, and the rule that playback needs YouTube Premium.
//!
//! Seaow Music never sees or stores a password. Signing in happens on Google's own pages in an
//! isolated, unprivileged WebView window restricted to official HTTPS Google/YouTube origins.
//! Offline master keys use a per-installation 256-bit CSPRNG secret (`master.key`, `0600`)
//! combined via HKDF-SHA256 with the active account identity.

mod account;
mod commands;
mod cookies;
mod mobile_verify;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_mobile;

pub use commands::*;
#[cfg(any(not(target_os = "android"), test))]
pub(crate) use cookies::is_trusted_auth_navigation;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use self::cookies::{restored_identity, sapisid_hash};
use crate::fs_secure;

#[cfg(not(target_os = "android"))]
const LOGIN_LABEL: &str = "login";
const LOGIN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
const SWITCH_URL: &str = "https://accounts.google.com/AccountChooser?ltmpl=music&service=youtube&uilel=3&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
#[cfg(not(target_os = "android"))]
const MUSIC_URL: &str = "https://music.youtube.com/";
const ORIGIN: &str = "https://music.youtube.com";
const MOBILE_COOKIE_SCOPE_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Plan {
    Premium,
    Free,
    #[default]
    Unknown,
}

#[derive(Clone, Serialize, Deserialize, Default)]
struct SavedIdentity {
    authuser: String,
    page_id: Option<String>,
    #[serde(default)]
    cookie_header: Option<String>,
    #[serde(default)]
    sapisid: Option<String>,
    #[serde(default)]
    cookie_scope_version: u32,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Clone)]
struct Session {
    signed_in: bool,
    plan: Plan,
    name: String,
    avatar: Option<String>,
    channel_id: Option<String>,
    cookie_header: String,
    sapisid: String,
    authuser: String,
    page_id: Option<String>,
    cookie_scope_version: u32,
    identity_switched_pending: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            signed_in: false,
            plan: Plan::Unknown,
            name: String::new(),
            avatar: None,
            channel_id: None,
            cookie_header: String::new(),
            sapisid: String::new(),
            authuser: "0".to_string(),
            page_id: None,
            cookie_scope_version: 0,
            identity_switched_pending: false,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthInfo {
    signed_in: bool,
    plan: Plan,
    name: String,
    avatar: Option<String>,
    channel_id: Option<String>,
}

pub struct Auth {
    session: Mutex<Session>,
    session_epoch: AtomicU64,
    refresh_lock: tokio::sync::Mutex<()>,
    cookie_file: PathBuf,
    identity_file: PathBuf,
    master_key: [u8; 32],
}

fn load_or_create_master_key(path: &Path) -> [u8; 32] {
    if let Ok(existing) = fs::read(path) {
        if existing.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&existing);
            let _ = fs_secure::set_private_file_permissions(path);
            return key;
        }
    }
    let mut key = [0u8; 32];
    let _ = getrandom::fill(&mut key);
    let _ = fs_secure::write_private_atomic(path, &key);
    key
}

impl Auth {
    pub fn new(data_dir: PathBuf) -> Arc<Self> {
        let _ = fs_secure::ensure_private_dir(&data_dir);
        let cookie_file = data_dir.join("yt-cookies.txt");
        let identity_file = data_dir.join("identity.json");
        let master_key_file = data_dir.join("master.key");
        let _ = fs::remove_file(&cookie_file);
        let master_key = load_or_create_master_key(&master_key_file);
        let mut session = Session::default();
        if let Ok(raw) = fs::read_to_string(&identity_file) {
            if let Ok(saved) = serde_json::from_str::<SavedIdentity>(&raw) {
                let legacy_android = cfg!(target_os = "android")
                    && saved.cookie_scope_version != MOBILE_COOKIE_SCOPE_VERSION;
                session = restored_identity(saved, cfg!(target_os = "android"));
                if legacy_android {
                    let clean = SavedIdentity {
                        authuser: session.authuser.clone(),
                        page_id: session.page_id.clone(),
                        ..SavedIdentity::default()
                    };
                    if let Ok(raw) = serde_json::to_string(&clean) {
                        let _ = fs_secure::write_private_atomic(&identity_file, raw.as_bytes());
                    }
                }
            }
        }
        Arc::new(Self {
            session: Mutex::new(session),
            session_epoch: AtomicU64::new(0),
            refresh_lock: tokio::sync::Mutex::new(()),
            cookie_file,
            identity_file,
            master_key,
        })
    }

    fn session(&self) -> Session {
        self.session.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn authuser(&self) -> String {
        let u = self.session().authuser;
        if u.is_empty() {
            "0".to_string()
        } else {
            u
        }
    }

    pub fn page_id(&self) -> Option<String> {
        self.session().page_id
    }

    pub fn set_identity(&self, authuser: String, page_id: Option<String>) {
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let changed = s.authuser != authuser || s.page_id != page_id;
        s.authuser = authuser.clone();
        s.page_id = page_id.clone();
        if changed {
            s.channel_id = None;
            if s.signed_in {
                s.plan = Plan::Unknown;
                s.name.clear();
                s.avatar = None;
                s.identity_switched_pending = true;
            }
        }
        let cookie_header = (!s.cookie_header.is_empty()).then(|| s.cookie_header.clone());
        let sapisid = (!s.sapisid.is_empty()).then(|| s.sapisid.clone());
        let cookie_scope_version = s.cookie_scope_version;
        let name = (!s.name.trim().is_empty()).then(|| s.name.clone());
        let saved = SavedIdentity {
            authuser,
            page_id,
            cookie_header,
            sapisid,
            cookie_scope_version,
            name,
        };
        if let Ok(raw) = serde_json::to_string(&saved) {
            let _ = fs_secure::write_private_atomic(&self.identity_file, raw.as_bytes());
        }
    }

    #[allow(dead_code)]
    pub fn set_authuser(&self, authuser: String) {
        let page_id = self.page_id();
        self.set_identity(authuser, page_id);
    }

    fn info(&self) -> AuthInfo {
        let s = self.session();
        AuthInfo {
            signed_in: s.signed_in,
            plan: s.plan,
            name: s.name,
            avatar: s.avatar,
            channel_id: s.channel_id,
        }
    }

    pub fn request_headers(&self) -> Option<(String, String)> {
        let s = self.session();
        if !s.signed_in || s.sapisid.is_empty() {
            return None;
        }
        #[cfg(target_os = "android")]
        if s.cookie_scope_version != MOBILE_COOKIE_SCOPE_VERSION {
            return None;
        }
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Some((
            s.cookie_header,
            format!("SAPISIDHASH {ts}_{}", sapisid_hash(ts, &s.sapisid, ORIGIN)),
        ))
    }

    pub fn check_playback(&self) -> Result<(), String> {
        let s = self.session();
        if !s.signed_in {
            Err("signin_required".into())
        } else if s.plan == Plan::Free {
            Err("premium_required".into())
        } else {
            Ok(())
        }
    }

    /// Account-bound 256-bit key derived via HKDF-SHA256 from the installation's CSPRNG master key
    /// and the active account identity. Returns `None` when signed out or on a non-Premium account.
    pub fn offline_key(&self) -> Option<[u8; 32]> {
        let s = self.session();
        if !s.signed_in || s.plan == Plan::Free {
            return None;
        }
        let authuser = if s.authuser.is_empty() {
            "0"
        } else {
            s.authuser.as_str()
        };
        let pid = s.page_id.as_deref().unwrap_or("default");
        let salt = format!("SEAOW-OFFLINE-ACCOUNT-V2:{authuser}:{pid}");
        let hk = Hkdf::<Sha256>::new(Some(salt.as_bytes()), &self.master_key);
        let mut okm = [0u8; 32];
        hk.expand(b"seaow-music-offline-account-key-v2", &mut okm)
            .ok()?;
        Some(okm)
    }

    pub fn cookie_file(&self) -> Option<PathBuf> {
        (self.session().signed_in && self.cookie_file.is_file()).then(|| self.cookie_file.clone())
    }

    /// Removes ephemeral credential artifacts (`yt-cookies.txt`) on clean shutdown.
    pub fn cleanup_ephemeral_files(&self) {
        let _ = fs::remove_file(&self.cookie_file);
    }

    #[cfg(test)]
    fn set_session(&self, session: Session) {
        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = session;
    }

    fn sign_out_locally(&self) {
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        self.session_epoch.fetch_add(1, Ordering::SeqCst);
        *s = Session::default();
        let _ = fs::remove_file(&self.cookie_file);
        let _ = fs::remove_file(&self.identity_file);
    }

    fn sign_out_locally_if_epoch(&self, expected_epoch: u64) -> bool {
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if self.session_epoch.load(Ordering::SeqCst) != expected_epoch {
            return false;
        }
        self.session_epoch.fetch_add(1, Ordering::SeqCst);
        *s = Session::default();
        let _ = fs::remove_file(&self.cookie_file);
        let _ = fs::remove_file(&self.identity_file);
        true
    }

    #[cfg(any(not(target_os = "android"), test))]
    fn write_cookie_if_epoch(
        &self,
        expected_epoch: u64,
        bytes: &[u8],
    ) -> std::io::Result<bool> {
        let _guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if self.session_epoch.load(Ordering::SeqCst) != expected_epoch {
            return Ok(false);
        }
        fs_secure::write_private_atomic(&self.cookie_file, bytes).map(|()| true)
    }

    fn commit_session_if_epoch(
        &self,
        expected_epoch: u64,
        session: Session,
        saved: Option<&SavedIdentity>,
    ) -> bool {
        let mut guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if self.session_epoch.load(Ordering::SeqCst) != expected_epoch {
            return false;
        }
        if let Some(identity) = saved {
            if let Ok(raw) = serde_json::to_string(identity) {
                let _ = fs_secure::write_private_atomic(&self.identity_file, raw.as_bytes());
            }
        }
        *guard = session;
        true
    }

    fn update_session_if_epoch<F>(&self, expected_epoch: u64, f: F) -> bool
    where
        F: FnOnce(&mut Session),
    {
        let mut guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if self.session_epoch.load(Ordering::SeqCst) != expected_epoch {
            return false;
        }
        f(&mut guard);
        true
    }

    fn update_and_save_session_if_epoch<F>(&self, expected_epoch: u64, f: F) -> bool
    where
        F: FnOnce(&mut Session),
    {
        let mut guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if self.session_epoch.load(Ordering::SeqCst) != expected_epoch {
            return false;
        }
        f(&mut guard);
        if guard.signed_in {
            let saved = SavedIdentity {
                authuser: guard.authuser.clone(),
                page_id: guard.page_id.clone(),
                cookie_header: (!guard.cookie_header.is_empty())
                    .then(|| guard.cookie_header.clone()),
                sapisid: (!guard.sapisid.is_empty()).then(|| guard.sapisid.clone()),
                cookie_scope_version: guard.cookie_scope_version,
                name: (!guard.name.trim().is_empty()).then(|| guard.name.clone()),
            };
            if let Ok(raw) = serde_json::to_string(&saved) {
                let _ = fs_secure::write_private_atomic(&self.identity_file, raw.as_bytes());
            }
        }
        true
    }

    #[cfg(any(target_os = "android", test))]
    fn info_if_epoch(&self, expected_epoch: u64) -> Option<AuthInfo> {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if self.session_epoch.load(Ordering::SeqCst) != expected_epoch {
            return None;
        }
        Some(AuthInfo {
            signed_in: guard.signed_in,
            plan: guard.plan,
            name: guard.name.clone(),
            avatar: guard.avatar.clone(),
            channel_id: guard.channel_id.clone(),
        })
    }
}
