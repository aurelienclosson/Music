//! Streaming Desktop OTA updater (`check_and_stage`, live `status`, and `install_and_restart`).
//!
//! Streams update payloads directly to a private `.part` file in `<local_dir>/updates`, reports
//! live chunk-by-chunk progress, cryptographically verifies Minisign + SHA-256 in a blocking pool,
//! swaps atomically, and enforces strict `verify -> stop subsystems -> drop SingleInstanceGuard ->
//! spawn(SEAOW_UPDATE_RESTART, SEAOW_NO_SHADOW=1)` ordering on install.

use std::path::PathBuf;
#[cfg(test)]
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use crate::ffi::runtime::FfiSeaowRuntime;
use crate::ffi::runtime_types::FfiCoreError;
use crate::library::fs_secure;

use super::storage::{ReleaseChannel, StorageBanner};
use super::updater_verify::{
    atomic_swap_staged_binary, create_unique_part_file, current_platform_key,
    evaluate_manifest_for_platform_with_switch, is_pinned_update_url, manifest_endpoint_url,
    set_executable_mode, staged_artifact_paths, validate_updates_dir,
    verify_file_signature_and_sha256, verify_staged_on_disk_for_channel, DesktopUpdateManifest,
    TempPartGuard, UpdaterError, MAX_UPDATE_DOWNLOAD_BYTES, SEAOW_DESKTOP_MINISIGN_PUBKEY_B64,
};

/// Live superset status snapshot compatible with both C-ABI callers and Flutter `UpdateState.fromJson`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopUpdateStatus {
    pub stage: String,
    pub progress: f64,
    pub percent: u8,
    pub got_bytes: u64,
    pub total_bytes: u64,
    pub checking: bool,
    pub up_to_date: bool,
    pub target_version: Option<String>,
    pub available_version: Option<String>,
    pub notes: Option<String>,
    pub release_notes: String,
    pub staged_path: Option<String>,
    pub error: Option<String>,
    pub reason: Option<String>,
}

impl Default for DesktopUpdateStatus {
    fn default() -> Self {
        Self {
            stage: "idle".into(),
            progress: 0.0,
            percent: 0,
            got_bytes: 0,
            total_bytes: 0,
            checking: false,
            up_to_date: false,
            target_version: None,
            available_version: None,
            notes: None,
            release_notes: String::new(),
            staged_path: None,
            error: None,
            reason: None,
        }
    }
}

#[derive(Debug, Clone)]
struct StagedContext {
    updates_dir: PathBuf,
    current_version: String,
    installed_channel: ReleaseChannel,
}

#[derive(Default)]
struct UpdaterRuntimeState {
    status: DesktopUpdateStatus,
    last_staged: Option<StagedContext>,
}

static UPDATE_STATE: OnceLock<Mutex<UpdaterRuntimeState>> = OnceLock::new();
static CHECK_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

fn update_state() -> &'static Mutex<UpdaterRuntimeState> {
    UPDATE_STATE.get_or_init(|| Mutex::new(UpdaterRuntimeState::default()))
}

struct InFlightResetGuard;

impl Drop for InFlightResetGuard {
    fn drop(&mut self) {
        CHECK_IN_FLIGHT.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
pub(crate) type SpawnInspectorFn = Arc<dyn Fn(&Path, &str) + Send + Sync>;

#[cfg(test)]
pub(crate) struct UpdateTestOverrides {
    pub base_url: Option<String>,
    pub pubkey_b64: Option<String>,
    pub skip_spawn: bool,
    pub spawn_inspector: Option<SpawnInspectorFn>,
}

#[cfg(test)]
static TEST_OVERRIDES: OnceLock<Mutex<Option<UpdateTestOverrides>>> = OnceLock::new();

#[cfg(test)]
pub(crate) fn set_test_overrides(overrides: Option<UpdateTestOverrides>) {
    let cell = TEST_OVERRIDES.get_or_init(|| Mutex::new(None));
    *cell.lock().unwrap_or_else(|e| e.into_inner()) = overrides;
}

#[cfg(test)]
pub(crate) fn reset_status_for_test() {
    let mut state = update_state().lock().unwrap_or_else(|e| e.into_inner());
    state.status = DesktopUpdateStatus::default();
    state.last_staged = None;
}

#[cfg(test)]
fn active_test_base_and_key() -> (Option<String>, String) {
    let cell = TEST_OVERRIDES.get_or_init(|| Mutex::new(None));
    let guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    match guard.as_ref() {
        Some(ov) => (
            ov.base_url.clone(),
            ov.pubkey_b64
                .clone()
                .unwrap_or_else(|| SEAOW_DESKTOP_MINISIGN_PUBKEY_B64.to_owned()),
        ),
        None => (None, SEAOW_DESKTOP_MINISIGN_PUBKEY_B64.to_owned()),
    }
}

#[cfg(not(test))]
fn active_pubkey() -> &'static str {
    SEAOW_DESKTOP_MINISIGN_PUBKEY_B64
}

/// Returns the latest non-blocking [`DesktopUpdateStatus`] snapshot.
pub fn status_snapshot() -> DesktopUpdateStatus {
    update_state()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .status
        .clone()
}

fn set_status(mutator: impl FnOnce(&mut UpdaterRuntimeState)) -> DesktopUpdateStatus {
    let mut guard = update_state().lock().unwrap_or_else(|e| e.into_inner());
    mutator(&mut guard);
    guard.status.clone()
}

fn build_http_client(#[cfg(test)] test_base: Option<&str>) -> Result<reqwest::Client, UpdaterError> {
    let mut builder = reqwest::Client::builder().connect_timeout(Duration::from_secs(10));

    #[cfg(test)]
    let use_strict_tls = test_base.is_none();
    #[cfg(not(test))]
    let use_strict_tls = true;

    if use_strict_tls {
        builder = builder
            .https_only(true)
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 3 {
                    attempt.error("too many update redirects")
                } else if is_pinned_update_url(attempt.url().as_str()) {
                    attempt.follow()
                } else {
                    attempt.error("unpinned update redirect rejected")
                }
            }));
    } else {
        #[cfg(test)]
        let base_owned = test_base.map(str::to_owned);
        #[cfg(test)]
        {
            builder = builder.redirect(reqwest::redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() >= 3 {
                    attempt.error("too many update redirects")
                } else if super::updater_verify::is_allowed_update_url_for_base(
                    attempt.url().as_str(),
                    base_owned.as_deref(),
                ) {
                    attempt.follow()
                } else {
                    attempt.error("unpinned test redirect rejected")
                }
            }));
        }
    }

    builder
        .build()
        .map_err(|e| UpdaterError::Network(e.to_string()))
}

async fn check_and_stage_async(
    channel: ReleaseChannel,
    installed_channel: ReleaseChannel,
    current_version: String,
    local_dir: PathBuf,
    lang: String,
) -> DesktopUpdateStatus {
    let outcome: Result<DesktopUpdateStatus, UpdaterError> = async {
        let updates_dir = validate_updates_dir(&local_dir)?;
        #[cfg(test)]
        let (test_base, pubkey_owned) = active_test_base_and_key();
        #[cfg(test)]
        let pubkey_str = pubkey_owned.as_str();
        #[cfg(not(test))]
        let pubkey_str = active_pubkey();

        let endpoint = {
            #[cfg(test)]
            {
                match test_base.as_deref() {
                    Some(base) => format!(
                        "{}/updates/{}/latest.json",
                        base.trim_end_matches('/'),
                        channel.slug()
                    ),
                    None => manifest_endpoint_url(channel),
                }
            }
            #[cfg(not(test))]
            {
                manifest_endpoint_url(channel)
            }
        };

        let client = build_http_client(
            #[cfg(test)]
            test_base.as_deref(),
        )?;
        let resp = client
            .get(&endpoint)
            .header("Cache-Control", "no-cache")
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| UpdaterError::Network(e.to_string()))?;

        if !resp.status().is_success() {
            return Err(UpdaterError::Network(format!("HTTP {}", resp.status())));
        }
        let manifest = resp
            .json::<DesktopUpdateManifest>()
            .await
            .map_err(|e| UpdaterError::Network(e.to_string()))?;

        let allow_channel_switch = channel != installed_channel;
        let Some(entry) = evaluate_manifest_for_platform_with_switch(
            &manifest,
            &current_version,
            current_platform_key(),
            allow_channel_switch,
            #[cfg(test)]
            test_base.as_deref(),
        )?
        else {
            return Ok(set_status(|st| {
                st.status = DesktopUpdateStatus {
                    stage: "upToDate".into(),
                    progress: 1.0,
                    percent: 100,
                    checking: false,
                    up_to_date: true,
                    ..DesktopUpdateStatus::default()
                };
            }));
        };

        let notes_opt = manifest.notes.clone().filter(|s| !s.trim().is_empty());
        let notes_str = notes_opt.clone().unwrap_or_default();

        if let Ok(existing) = verify_staged_on_disk_for_channel(
            &updates_dir,
            &current_version,
            Some(installed_channel),
            pubkey_str,
        ) {
            if existing.version == manifest.version.trim() && existing.channel == Some(channel) {
                let staged_str = existing.binary_path.to_string_lossy().into_owned();
                return Ok(set_status(|st| {
                    st.last_staged = Some(StagedContext {
                        updates_dir: updates_dir.clone(),
                        current_version: current_version.clone(),
                        installed_channel,
                    });
                    st.status = DesktopUpdateStatus {
                        stage: "ready".into(),
                        progress: 1.0,
                        percent: 100,
                        checking: false,
                        up_to_date: false,
                        target_version: Some(existing.version.clone()),
                        available_version: Some(existing.version),
                        notes: notes_opt.clone(),
                        release_notes: notes_str.clone(),
                        staged_path: Some(staged_str),
                        ..DesktopUpdateStatus::default()
                    };
                }));
            }
        }

        set_status(|st| {
            st.status = DesktopUpdateStatus {
                stage: "downloading".into(),
                progress: 0.0,
                percent: 0,
                got_bytes: 0,
                total_bytes: 0,
                checking: false,
                up_to_date: false,
                target_version: Some(manifest.version.clone()),
                available_version: Some(manifest.version.clone()),
                notes: notes_opt.clone(),
                release_notes: notes_str.clone(),
                staged_path: None,
                error: None,
                reason: None,
            };
        });

        let dl_resp = client
            .get(&entry.url)
            .timeout(Duration::from_secs(15 * 60))
            .send()
            .await
            .map_err(|e| UpdaterError::Network(e.to_string()))?;
        if !dl_resp.status().is_success() {
            return Err(UpdaterError::Network(format!("HTTP {}", dl_resp.status())));
        }
        let total_bytes = dl_resp.content_length().unwrap_or(0);
        if total_bytes > MAX_UPDATE_DOWNLOAD_BYTES {
            return Err(UpdaterError::PayloadTooLarge);
        }

        let (part_path, std_file) = create_unique_part_file(&updates_dir)?;
        let mut part_guard = TempPartGuard::new(part_path.clone());
        let mut async_file = tokio::fs::File::from_std(std_file);
        let mut stream = dl_resp.bytes_stream();
        let mut got_bytes: u64 = 0;

        while let Some(chunk_res) = stream.next().await {
            let chunk = chunk_res.map_err(|e| UpdaterError::Network(e.to_string()))?;
            got_bytes = got_bytes
                .checked_add(chunk.len() as u64)
                .ok_or(UpdaterError::PayloadTooLarge)?;
            if got_bytes > MAX_UPDATE_DOWNLOAD_BYTES {
                return Err(UpdaterError::PayloadTooLarge);
            }
            async_file
                .write_all(&chunk)
                .await
                .map_err(|e| UpdaterError::Io(e.to_string()))?;

            let progress = if total_bytes > 0 {
                (got_bytes as f64 / total_bytes as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let percent = (progress * 100.0).round().clamp(0.0, 100.0) as u8;
            set_status(|st| {
                st.status.got_bytes = got_bytes;
                st.status.total_bytes = total_bytes;
                st.status.progress = progress;
                st.status.percent = percent;
            });
        }

        async_file
            .flush()
            .await
            .map_err(|e| UpdaterError::Io(e.to_string()))?;
        async_file
            .sync_all()
            .await
            .map_err(|e| UpdaterError::Io(e.to_string()))?;
        drop(async_file);

        set_status(|st| {
            st.status.stage = "verifying".into();
            st.status.progress = 1.0;
            st.status.percent = 100;
            st.status.got_bytes = got_bytes;
            st.status.total_bytes = total_bytes.max(got_bytes);
        });

        let verify_path = part_path.clone();
        let verify_sig = entry.signature.clone();
        let verify_sha = entry.sha256.clone();
        let verify_pubkey = pubkey_str.to_owned();
        let computed_sha = tokio::task::spawn_blocking(move || {
            verify_file_signature_and_sha256(
                &verify_path,
                &verify_sig,
                verify_sha.as_deref(),
                &verify_pubkey,
            )
        })
        .await
        .map_err(|e| UpdaterError::Io(e.to_string()))??;

        let paths = staged_artifact_paths(&updates_dir);
        atomic_swap_staged_binary(&updates_dir, &part_path, &paths.final_bin)?;
        part_guard.disarm();

        fs_secure::write_private_atomic(&paths.sig_file, entry.signature.trim().as_bytes())
            .map_err(|e| UpdaterError::Io(e.to_string()))?;
        fs_secure::write_private_atomic(&paths.sha256_file, computed_sha.as_bytes())
            .map_err(|e| UpdaterError::Io(e.to_string()))?;
        fs_secure::write_private_atomic(&paths.version_file, manifest.version.trim().as_bytes())
            .map_err(|e| UpdaterError::Io(e.to_string()))?;
        fs_secure::write_private_atomic(&paths.channel_file, channel.slug().as_bytes())
            .map_err(|e| UpdaterError::Io(e.to_string()))?;

        let staged_str = paths.final_bin.to_string_lossy().into_owned();
        Ok(set_status(|st| {
            st.last_staged = Some(StagedContext {
                updates_dir: updates_dir.clone(),
                current_version: current_version.clone(),
                installed_channel,
            });
            st.status = DesktopUpdateStatus {
                stage: "ready".into(),
                progress: 1.0,
                percent: 100,
                got_bytes,
                total_bytes: total_bytes.max(got_bytes),
                checking: false,
                up_to_date: false,
                target_version: Some(manifest.version.trim().to_owned()),
                available_version: Some(manifest.version.trim().to_owned()),
                notes: notes_opt,
                release_notes: notes_str,
                staged_path: Some(staged_str),
                error: None,
                reason: None,
            };
        }))
    }
    .await;

    match outcome {
        Ok(snapshot) => snapshot,
        Err(err) => {
            let localized = err.user_message(&lang);
            set_status(|st| {
                st.status.stage = "error".into();
                st.status.checking = false;
                st.status.error = Some(localized.clone());
                st.status.reason = Some(localized);
            })
        }
    }
}

/// Checks `latest.json`, streams any newer signed binary to `<local_dir>/updates`, verifies
/// Minisign + SHA-256, and returns the terminal [`DesktopUpdateStatus`].
pub fn check_and_stage(
    runtime: Option<&Arc<FfiSeaowRuntime>>,
    channel: ReleaseChannel,
    installed_channel: ReleaseChannel,
    current_version: String,
    local_dir: PathBuf,
    lang: String,
) -> DesktopUpdateStatus {
    if CHECK_IN_FLIGHT.swap(true, Ordering::SeqCst) {
        return status_snapshot();
    }
    let _reset = InFlightResetGuard;

    set_status(|st| {
        st.status = DesktopUpdateStatus {
            stage: "checking".into(),
            checking: true,
            ..DesktopUpdateStatus::default()
        };
    });

    let fallback_lang = lang.clone();
    let fut = check_and_stage_async(channel, installed_channel, current_version, local_dir, lang);
    if let Some(rt) = runtime {
        rt.tokio_rt().block_on(fut)
    } else {
        match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(temp_rt) => temp_rt.block_on(fut),
            Err(err) => {
                let localized = UpdaterError::Io(err.to_string()).user_message(&fallback_lang);
                set_status(|st| {
                    st.status.stage = "error".into();
                    st.status.checking = false;
                    st.status.error = Some(localized.clone());
                    st.status.reason = Some(localized);
                })
            }
        }
    }
}

/// Re-verifies the staged binary on disk, shuts down desktop subsystems, releases
/// `SingleInstanceGuard` STRICTLY BEFORE spawning, and launches the verified update binary.
pub fn install_and_restart(
    local_dir_override: Option<PathBuf>,
    current_version_override: Option<String>,
    lang: &str,
) -> Result<Value, FfiCoreError> {
    let last_ctx = update_state()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .last_staged
        .clone();

    let updates_dir = match local_dir_override {
        Some(dir) => validate_updates_dir(&dir).map_err(|e| e.to_ffi_error())?,
        None => match last_ctx.as_ref() {
            Some(ctx) => ctx.updates_dir.clone(),
            None => {
                let banner = StorageBanner::resolve(ReleaseChannel::detect())
                    .map_err(|e| UpdaterError::Io(e.to_string()).to_ffi_error())?;
                validate_updates_dir(&banner.local_dir).map_err(|e| e.to_ffi_error())?
            }
        },
    };

    let installed_channel = last_ctx
        .as_ref()
        .map(|c| c.installed_channel)
        .unwrap_or_else(ReleaseChannel::detect);

    let current_version = current_version_override
        .or_else(|| last_ctx.map(|c| c.current_version))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());

    #[cfg(test)]
    let (_, pubkey_owned) = active_test_base_and_key();
    #[cfg(test)]
    let pubkey_str = pubkey_owned.as_str();
    #[cfg(not(test))]
    let pubkey_str = active_pubkey();

    // Step 1: Re-verify staged binary on disk BEFORE stopping subsystems or releasing lock!
    let verified = match verify_staged_on_disk_for_channel(
        &updates_dir,
        &current_version,
        Some(installed_channel),
        pubkey_str,
    ) {
        Ok(v) => v,
        Err(err) => {
            let localized = err.user_message(lang);
            set_status(|st| {
                st.status.stage = "error".into();
                st.status.checking = false;
                st.status.staged_path = None;
                st.status.error = Some(localized.clone());
                st.status.reason = Some(localized);
            });
            return Err(err.to_ffi_error());
        }
    };

    set_status(|st| {
        st.status.stage = "installing".into();
        st.status.checking = false;
        st.status.error = None;
        st.status.reason = None;
    });

    // Step 2: Shut down all active desktop subsystems cleanly.
    super::audio::stop_all_active();
    super::discord_ipc::disconnect_global_sync();
    super::media_transport::stop_global();
    super::browser_auth::cancel_active_google_auth();

    // Step 3: Release SingleInstanceGuard STRICTLY BEFORE spawning the installer/updated process!
    let _ = super::instance::release_all_instance_guards();

    // Step 4: Spawn the verified executable with SEAOW_UPDATE_RESTART=<pid> and SEAOW_NO_SHADOW=1.
    #[cfg(test)]
    {
        let (skip_spawn, inspector) = {
            let cell = TEST_OVERRIDES.get_or_init(|| Mutex::new(None));
            let guard = cell.lock().unwrap_or_else(|e| e.into_inner());
            match guard.as_ref() {
                Some(ov) => (ov.skip_spawn, ov.spawn_inspector.clone()),
                None => (false, None),
            }
        };
        if let Some(hook) = inspector {
            hook(&verified.binary_path, &verified.version);
        }
        if skip_spawn {
            return Ok(json!({
                "launched": true,
                "shouldExit": true,
                "targetVersion": verified.version,
                "stagedPath": verified.binary_path.to_string_lossy(),
            }));
        }
    }

    if let Err(err) = set_executable_mode(&verified.binary_path) {
        let localized = err.user_message(lang);
        set_status(|st| {
            st.status.stage = "error".into();
            st.status.error = Some(localized.clone());
            st.status.reason = Some(localized);
        });
        return Err(err.to_ffi_error());
    }

    let mut cmd = Command::new(&verified.binary_path);
    cmd.env("SEAOW_UPDATE_RESTART", std::process::id().to_string());
    cmd.env("SEAOW_NO_SHADOW", "1");

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        super::instance::allow_foreground_for(None);
        cmd.creation_flags(0x0800_0000);
    }

    if let Err(spawn_err) = cmd.spawn() {
        let err = UpdaterError::SpawnFailed(spawn_err.to_string());
        let localized = err.user_message(lang);
        set_status(|st| {
            st.status.stage = "error".into();
            st.status.error = Some(localized.clone());
            st.status.reason = Some(localized);
        });
        return Err(err.to_ffi_error());
    }

    Ok(json!({
        "launched": true,
        "shouldExit": true,
        "targetVersion": verified.version,
        "stagedPath": verified.binary_path.to_string_lossy(),
    }))
}
