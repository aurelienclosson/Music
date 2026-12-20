//! Persistent Last.fm `auth.getMobileSession` store, legacy migration, and transient scrobble
//! retry queue confined strictly to `<local_dir>/lastfm_session.json` (`0600` atomic permissions).
//!
//! Enforces zero hardcoded secrets and zero user-supplied API keys:
//! - Application credentials resolve strictly from runtime `SEAOW_LASTFM_API_KEY` and
//!   `SEAOW_LASTFM_API_SECRET` environment variables, falling back to compile-time `option_env!`.
//! - Automatically migrates `<local_dir>/lastfm_session.txt` and `v1.0.10` `<config_dir>/settings.json`
//!   sessions on startup without forcing existing users to reconnect.
//! - Queues up to 50 failed scrobbles on transient Last.fm/network errors and clears expired
//!   stored sessions automatically when Last.fm returns error code `9` (Invalid session key).

use std::collections::VecDeque;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::CoreError;
use crate::library::fs_secure;

use super::lastfm_http::{LastFmCredentials, LastFmError, LastFmHttpClient, LastFmTrack};

const MAX_PENDING_SCROBBLES: usize = 50;
const MAX_USERNAME_CHARS: usize = 128;
const MAX_PASSWORD_CHARS: usize = 256;

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn clean_credential_token(raw: &str, max_chars: usize) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > max_chars
        || trimmed.chars().any(char::is_control)
    {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Resolves `(SEAOW_LASTFM_API_KEY, SEAOW_LASTFM_API_SECRET)` from runtime environment variables
/// first, then compile-time `option_env!`, with zero hardcoded values.
pub fn resolve_app_lastfm_api_credentials() -> Option<(String, String)> {
    let rt_key = std::env::var("SEAOW_LASTFM_API_KEY")
        .ok()
        .and_then(|v| clean_credential_token(&v, 128));
    let rt_secret = std::env::var("SEAOW_LASTFM_API_SECRET")
        .ok()
        .and_then(|v| clean_credential_token(&v, 128));
    if let (Some(k), Some(s)) = (rt_key, rt_secret) {
        return Some((k, s));
    }

    let ct_key = option_env!("SEAOW_LASTFM_API_KEY").and_then(|v| clean_credential_token(v, 128));
    let ct_secret =
        option_env!("SEAOW_LASTFM_API_SECRET").and_then(|v| clean_credential_token(v, 128));
    match (ct_key, ct_secret) {
        (Some(k), Some(s)) => Some((k, s)),
        _ => None,
    }
}

/// Persisted Last.fm user session stored atomically (`0600`) in `<local_dir>/lastfm_session.json`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedLastFmSession {
    pub username: String,
    pub session_key: String,
    #[serde(default)]
    pub connected_at: u64,
}

impl fmt::Debug for PersistedLastFmSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedLastFmSession")
            .field("username", &self.username)
            .field("session_key", &"[REDACTED]")
            .field("connected_at", &self.connected_at)
            .finish()
    }
}

/// Read-only Last.fm connection snapshot exposed to Desktop and UniFFI Android UIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LastFmStatus {
    pub connected: bool,
    pub username: Option<String>,
    pub configured: bool,
    pub pending_scrobbles: usize,
}

/// Thread-safe Last.fm session persistence and scrobble coordinator owned by [`crate::runtime::SeaowRuntime`].
pub struct LastFmSessionStore {
    session_path: PathBuf,
    legacy_txt_path: PathBuf,
    client: Arc<LastFmHttpClient>,
    app_creds_override: Option<(String, String)>,
    legacy_app_creds: Option<(String, String)>,
    session: RwLock<Option<PersistedLastFmSession>>,
    pending_scrobbles: Mutex<VecDeque<(LastFmTrack, u64)>>,
}

impl LastFmSessionStore {
    /// Opens `<local_dir>/lastfm_session.json`, automatically migrating legacy session files if needed.
    pub fn open(local_dir: &Path, config_dir: &Path, client: Arc<LastFmHttpClient>) -> Self {
        Self::open_with_override(local_dir, config_dir, client, None)
    }

    pub(crate) fn open_with_override(
        local_dir: &Path,
        config_dir: &Path,
        client: Arc<LastFmHttpClient>,
        app_creds_override: Option<(String, String)>,
    ) -> Self {
        let session_path = local_dir.join("lastfm_session.json");
        let legacy_txt_path = local_dir.join("lastfm_session.txt");
        let settings_val = fs::read_to_string(config_dir.join("settings.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());

        let legacy_app_creds = settings_val.as_ref().and_then(|v| {
            let key = v
                .pointer("/lastfm/apiKey")
                .or_else(|| v.get("lastfmApiKey"))
                .and_then(Value::as_str)
                .and_then(|s| clean_credential_token(s, 128))?;
            let secret = v
                .pointer("/lastfm/apiSecret")
                .or_else(|| v.get("lastfmApiSecret"))
                .and_then(Value::as_str)
                .and_then(|s| clean_credential_token(s, 128))?;
            Some((key, secret))
        });

        let loaded = Self::load_existing(&session_path).or_else(|| {
            let migrated =
                Self::migrate_legacy(&legacy_txt_path, settings_val.as_ref())?;
            if let Ok(bytes) = serde_json::to_vec(&migrated) {
                if fs_secure::write_private_atomic(&session_path, &bytes).is_ok() {
                    let _ = fs::remove_file(&legacy_txt_path);
                }
            }
            Some(migrated)
        });

        Self {
            session_path,
            legacy_txt_path,
            client,
            app_creds_override,
            legacy_app_creds,
            session: RwLock::new(loaded),
            pending_scrobbles: Mutex::new(VecDeque::new()),
        }
    }

    fn load_existing(session_path: &Path) -> Option<PersistedLastFmSession> {
        let raw = fs::read_to_string(session_path).ok()?;
        let parsed: PersistedLastFmSession = serde_json::from_str(&raw).ok()?;
        let username = clean_credential_token(&parsed.username, MAX_USERNAME_CHARS)?;
        let session_key = clean_credential_token(&parsed.session_key, 256)?;
        let _ = fs_secure::set_private_file_permissions(session_path);
        Some(PersistedLastFmSession {
            username,
            session_key,
            connected_at: parsed.connected_at,
        })
    }

    fn migrate_legacy(
        legacy_txt_path: &Path,
        settings_val: Option<&Value>,
    ) -> Option<PersistedLastFmSession> {
        let settings_user = settings_val.and_then(|v| {
            v.get("lastfmUsername")
                .or_else(|| v.pointer("/lastfm/username"))
                .and_then(Value::as_str)
                .and_then(|s| clean_credential_token(s, MAX_USERNAME_CHARS))
        });

        if let Ok(raw_txt) = fs::read_to_string(legacy_txt_path) {
            if let Some(sk) = clean_credential_token(&raw_txt, 256) {
                return Some(PersistedLastFmSession {
                    username: settings_user.unwrap_or_else(|| "Last.fm".into()),
                    session_key: sk,
                    connected_at: now_unix_secs(),
                });
            }
        }

        let settings_sk = settings_val.and_then(|v| {
            v.pointer("/lastfm/sessionKey")
                .or_else(|| v.get("lastfmSessionKey"))
                .and_then(Value::as_str)
                .and_then(|s| clean_credential_token(s, 256))
        })?;
        Some(PersistedLastFmSession {
            username: settings_user?,
            session_key: settings_sk,
            connected_at: now_unix_secs(),
        })
    }

    fn resolve_api_pair(&self) -> Option<(String, String)> {
        self.app_creds_override
            .clone()
            .or_else(resolve_app_lastfm_api_credentials)
            .or_else(|| self.legacy_app_creds.clone())
    }

    /// Authenticates `username` + `password` via Last.fm `auth.getMobileSession` and persists the
    /// resulting session key atomically (`0600`) to `<local_dir>/lastfm_session.json`.
    pub async fn authenticate(&self, username: &str, password: &str) -> Result<String, CoreError> {
        let Some(clean_user) = clean_credential_token(username, MAX_USERNAME_CHARS) else {
            return Err(CoreError::InvalidInput(
                "Please enter your Last.fm username.".into(),
            ));
        };
        if password.is_empty()
            || password.chars().count() > MAX_PASSWORD_CHARS
            || password.chars().any(char::is_control)
        {
            return Err(CoreError::InvalidInput(
                "Please enter your Last.fm password.".into(),
            ));
        }
        let Some((api_key, api_secret)) = self.resolve_api_pair() else {
            return Err(CoreError::ServiceUnavailable(
                "Last.fm sign-in is currently unavailable.".into(),
            ));
        };

        let mobile = self
            .client
            .get_mobile_session(&api_key, &api_secret, &clean_user, password)
            .await
            .map_err(CoreError::from)?;
        let saved = PersistedLastFmSession {
            username: mobile.username.clone(),
            session_key: mobile.session_key,
            connected_at: now_unix_secs(),
        };
        let encoded = serde_json::to_vec(&saved).map_err(|_| {
            CoreError::Storage("Unable to save your Last.fm session on this device.".into())
        })?;
        fs_secure::write_private_atomic(&self.session_path, &encoded).map_err(|_| {
            CoreError::Storage("Unable to save your Last.fm session on this device.".into())
        })?;
        let _ = fs::remove_file(&self.legacy_txt_path);
        *self.session.write().unwrap_or_else(|e| e.into_inner()) = Some(saved);
        Ok(mobile.username)
    }

    /// Disconnects the stored Last.fm account, clears pending scrobbles, and deletes `lastfm_session.json`.
    pub fn disconnect(&self) -> Result<(), CoreError> {
        *self.session.write().unwrap_or_else(|e| e.into_inner()) = None;
        self.pending_scrobbles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        for path in [&self.session_path, &self.legacy_txt_path] {
            if let Err(err) = fs::remove_file(path) {
                if err.kind() != io::ErrorKind::NotFound {
                    return Err(CoreError::Storage(
                        "Unable to remove your Last.fm session from this device.".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn connected_username(&self) -> Option<String> {
        self.session
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.username.clone())
    }

    pub fn status(&self) -> LastFmStatus {
        let username = self.connected_username();
        let pending_scrobbles = self
            .pending_scrobbles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len();
        LastFmStatus {
            connected: username.is_some(),
            username,
            configured: self.resolve_api_pair().is_some(),
            pending_scrobbles,
        }
    }

    /// Builds complete [`LastFmCredentials`] when both app API credentials and a user session exist.
    pub fn credentials(&self) -> Option<LastFmCredentials> {
        let (api_key, api_secret) = self.resolve_api_pair()?;
        let session_key = self
            .session
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.session_key.clone())?;
        Some(LastFmCredentials {
            api_key,
            api_secret,
            session_key,
        })
    }

    fn effective_credentials(&self, provided: Option<&LastFmCredentials>) -> (LastFmCredentials, bool) {
        let stored_sk = self
            .session
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.session_key.clone())
            .unwrap_or_default();
        let app_pair = self.resolve_api_pair();

        let p_key = provided.map(|p| p.api_key.trim()).filter(|s| !s.is_empty());
        let p_sec = provided
            .map(|p| p.api_secret.trim())
            .filter(|s| !s.is_empty());
        let p_sk = provided
            .map(|p| p.session_key.trim())
            .filter(|s| !s.is_empty());

        let used_stored_sk = p_sk.is_none() && !stored_sk.is_empty();
        let creds = LastFmCredentials {
            api_key: p_key
                .map(str::to_owned)
                .or_else(|| app_pair.as_ref().map(|(k, _)| k.clone()))
                .unwrap_or_default(),
            api_secret: p_sec
                .map(str::to_owned)
                .or_else(|| app_pair.as_ref().map(|(_, s)| s.clone()))
                .unwrap_or_default(),
            session_key: p_sk.map(str::to_owned).unwrap_or(stored_sk),
        };
        (creds, used_stored_sk)
    }

    fn clear_if_expired_stored_session(&self, err: &LastFmError, used_stored_sk: bool) {
        if used_stored_sk && matches!(err, LastFmError::Api { code: 9, .. }) {
            let _ = self.disconnect();
        }
    }

    fn enqueue_pending(&self, track: LastFmTrack, timestamp_secs: u64) {
        let mut guard = self
            .pending_scrobbles
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.len() >= MAX_PENDING_SCROBBLES {
            guard.pop_front();
        }
        guard.push_back((track, timestamp_secs));
    }

    async fn flush_pending_best_effort(&self, creds: &LastFmCredentials, used_stored_sk: bool) {
        loop {
            let next_item = self
                .pending_scrobbles
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front();
            let Some((queued_track, queued_ts)) = next_item else {
                break;
            };
            if let Err(err) = self.client.scrobble(creds, &queued_track, queued_ts).await {
                self.clear_if_expired_stored_session(&err, used_stored_sk);
                if err.is_transient() {
                    let mut guard = self
                        .pending_scrobbles
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if guard.len() < MAX_PENDING_SCROBBLES {
                        guard.push_front((queued_track, queued_ts));
                    }
                    break;
                }
            }
        }
    }

    /// Sends `track.updateNowPlaying`, automatically filling blank credential fields from the stored session.
    pub async fn update_now_playing(
        &self,
        provided: Option<&LastFmCredentials>,
        track: &LastFmTrack,
    ) -> Result<Value, LastFmError> {
        let (creds, used_stored_sk) = self.effective_credentials(provided);
        match self.client.update_now_playing(&creds, track).await {
            Ok(val) => {
                self.flush_pending_best_effort(&creds, used_stored_sk).await;
                Ok(val)
            }
            Err(err) => {
                self.clear_if_expired_stored_session(&err, used_stored_sk);
                Err(err)
            }
        }
    }

    /// Sends `track.scrobble`, queuing transient failures (up to 50 tracks) and flushing queued
    /// scrobbles on the next successful call.
    pub async fn scrobble(
        &self,
        provided: Option<&LastFmCredentials>,
        track: &LastFmTrack,
        timestamp_secs: u64,
    ) -> Result<Value, LastFmError> {
        let (creds, used_stored_sk) = self.effective_credentials(provided);
        match self.client.scrobble(&creds, track, timestamp_secs).await {
            Ok(val) => {
                self.flush_pending_best_effort(&creds, used_stored_sk).await;
                Ok(val)
            }
            Err(err) => {
                self.clear_if_expired_stored_session(&err, used_stored_sk);
                if err.is_transient() && timestamp_secs > 0 {
                    self.enqueue_pending(track.clone(), timestamp_secs);
                }
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::json;

    use super::*;
    use crate::error::CoreErrorKind;

    fn temp_dirs(label: &str) -> (PathBuf, PathBuf) {
        let mut salt = [0u8; 6];
        let _ = getrandom::fill(&mut salt);
        let hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
        let base = std::env::temp_dir().join(format!("seaow-lfm-sess-{label}-{hex}"));
        let local = base.join("local");
        let cfg = base.join("config");
        fs::create_dir_all(&local).unwrap();
        fs::create_dir_all(&cfg).unwrap();
        (local, cfg)
    }

    fn spawn_lastfm_mock<F>(expected_reqs: usize, handler: F) -> (String, Arc<Mutex<Vec<String>>>)
    where
        F: Fn(usize, &str) -> (u16, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let bodies_bg = Arc::clone(&bodies);
        let handler = Arc::new(handler);
        std::thread::spawn(move || {
            for idx in 0..expected_reqs {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = vec![0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let raw = String::from_utf8_lossy(&buf[..n]).into_owned();
                let body = raw
                    .split_once("\r\n\r\n")
                    .map_or("", |(_, b)| b)
                    .to_owned();
                bodies_bg.lock().unwrap().push(body.clone());
                let (status, resp_body) = handler(idx, &body);
                let http_resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(http_resp.as_bytes());
            }
        });
        (format!("http://{addr}/2.0/"), bodies)
    }

    #[tokio::test]
    async fn authenticate_persists_0600_session_reloads_queues_transient_scrobbles_and_disconnects() {
        let (local, cfg) = temp_dirs("auth");
        let counter = Arc::new(AtomicUsize::new(0));
        let counter_bg = Arc::clone(&counter);
        let (endpoint, captured) = spawn_lastfm_mock(5, move |_, body| {
            let step = counter_bg.fetch_add(1, Ordering::SeqCst);
            if body.contains("auth.getMobileSession") {
                if body.contains("wrongpass") {
                    (200, json!({"error": 4, "message": "Invalid authentication token"}).to_string())
                } else {
                    (200, json!({"session": {"name": "AurelMusic", "key": "sk_live_987654"}}).to_string())
                }
            } else if step == 2 {
                // Transient error 16 on first scrobble -> queued!
                (200, json!({"error": 16, "message": "Temporary error"}).to_string())
            } else {
                (200, json!({"scrobbles": {"@attr": {"accepted": 1}}}).to_string())
            }
        });

        let client = Arc::new(LastFmHttpClient::with_endpoint(endpoint));
        let store = LastFmSessionStore::open_with_override(
            &local,
            &cfg,
            Arc::clone(&client),
            Some(("test_api_key_01".into(), "test_api_secret_01".into())),
        );
        assert!(!store.status().connected);
        assert!(store.status().configured);

        // 1. Wrong password maps to localized zero-jargon InvalidCredentials
        let bad = store.authenticate("aurel", "wrongpass").await.unwrap_err();
        assert_eq!(bad.kind(), CoreErrorKind::InvalidCredentials);
        assert_eq!(bad.user_message("fr"), "Identifiants Last.fm incorrects.");
        assert!(!local.join("lastfm_session.json").exists());

        // 2. Valid credentials persist 0600 lastfm_session.json and sign with RFC 1321 api_sig
        let user = store.authenticate("aurel", "good_password").await.unwrap();
        assert_eq!(user, "AurelMusic");
        assert_eq!(store.connected_username().as_deref(), Some("AurelMusic"));
        assert!(local.join("lastfm_session.json").is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(local.join("lastfm_session.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        assert!(captured.lock().unwrap()[1].contains("api_sig="));

        // 3. Reloading a fresh store reads persisted session automatically
        let reloaded = LastFmSessionStore::open_with_override(
            &local,
            &cfg,
            Arc::clone(&client),
            Some(("test_api_key_01".into(), "test_api_secret_01".into())),
        );
        assert_eq!(reloaded.connected_username().as_deref(), Some("AurelMusic"));

        // 4. Transient scrobble failure queues item, then next scrobble flushes both!
        let track1 = LastFmTrack {
            artist: "Daft Punk".into(),
            track: "Voyager".into(),
            album: Some("Discovery".into()),
            duration_secs: Some(227),
        };
        let track2 = LastFmTrack {
            artist: "Daft Punk".into(),
            track: "Veridis Quo".into(),
            album: Some("Discovery".into()),
            duration_secs: Some(345),
        };
        assert!(reloaded
            .scrobble(Some(&LastFmCredentials::default()), &track1, 1_760_000_100)
            .await
            .is_err());
        assert_eq!(reloaded.status().pending_scrobbles, 1);

        reloaded.scrobble(None, &track2, 1_760_000_400).await.unwrap();
        assert_eq!(reloaded.status().pending_scrobbles, 0);
        assert_eq!(captured.lock().unwrap().len(), 5);

        // 5. Disconnect removes lastfm_session.json
        reloaded.disconnect().unwrap();
        assert!(!reloaded.status().connected);
        assert!(!local.join("lastfm_session.json").exists());

        let _ = fs::remove_dir_all(local.parent().unwrap());
    }

    #[tokio::test]
    async fn migrates_legacy_txt_and_v1_settings_and_clears_expired_session_on_code_9() {
        let (local, cfg) = temp_dirs("migrate");
        fs::write(local.join("lastfm_session.txt"), "legacy_sk_001\n").unwrap();
        fs::write(
            cfg.join("settings.json"),
            json!({"lastfmUsername": "LegacyUser"}).to_string(),
        )
        .unwrap();

        let (endpoint, _) = spawn_lastfm_mock(1, |_, _| {
            (200, json!({"error": 9, "message": "Invalid session key - Please re-authenticate"}).to_string())
        });
        let client = Arc::new(LastFmHttpClient::with_endpoint(endpoint));
        let store = LastFmSessionStore::open_with_override(
            &local,
            &cfg,
            client,
            Some(("k".into(), "s".into())),
        );
        assert_eq!(store.connected_username().as_deref(), Some("LegacyUser"));
        assert!(!local.join("lastfm_session.txt").exists());
        assert!(local.join("lastfm_session.json").is_file());

        // Error code 9 invalidates and deletes the expired stored session automatically.
        let err = store
            .update_now_playing(
                None,
                &LastFmTrack {
                    artist: "Justice".into(),
                    track: "Genesis".into(),
                    album: None,
                    duration_secs: None,
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(err, LastFmError::Api { code: 9, .. }));
        assert!(store.connected_username().is_none());
        assert!(!local.join("lastfm_session.json").exists());

        let _ = fs::remove_dir_all(local.parent().unwrap());
    }
}
