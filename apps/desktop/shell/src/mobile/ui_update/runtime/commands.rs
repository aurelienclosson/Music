//! Tauri IPC command handlers for checking, downloading, cancelling,
//! activating, and confirming Android OTA UI updates.

use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

use tauri::{AppHandle, Manager, Url, WebviewWindow};
use tokio::task::JoinSet;

use super::lifecycle::{
    asset_url, bootstrap_matches, checked, document_url, now_secs, pending_boot_token,
    random_token, response_bytes, runtime, transport,
};
use super::super::{
    manifest::{UiResult, VerifiedManifest, MAX_ENVELOPE_BYTES},
    provider::Generation,
};
use super::{
    policy, AvailableRelease, BootInfo, Phase, UiRuntime, UiUpdateState, BOOT_TIMEOUT,
    MANIFEST_URL, TRUSTED_KEY,
};

#[tauri::command]
pub fn ui_update_state(app: AppHandle) -> UiResult<UiUpdateState> {
    app.try_state::<Arc<UiRuntime>>()
        .ok_or("ui_update_unsupported".to_owned())?
        .state()
}

#[tauri::command]
pub async fn ui_update_check(app: AppHandle, window: WebviewWindow) -> UiResult<UiUpdateState> {
    let runtime = runtime(&app, &window)?;
    let operation = {
        let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
        if inner.store.is_none() {
            return Err("ui_storage_unavailable".into());
        }
        inner.begin_operation(Phase::Checking)?
    };
    runtime.emit();
    let result = checked(&operation.cancel, async {
        let client = transport()?;
        let response = client
            .get(MANIFEST_URL)
            .send()
            .await
            .map_err(|_| "ui_update_network")?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
            if !inner.current_operation(&operation) {
                return Err("ui_update_cancelled".into());
            }
            inner.clear_offer();
            inner.state.phase = Phase::Idle;
            return Ok(());
        }
        let bytes =
            response_bytes(response, MAX_ENVELOPE_BYTES as u64, &operation.cancel, None).await?;
        let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
        if !inner.current_operation(&operation) {
            return Err("ui_update_cancelled".into());
        }
        let manifest = match VerifiedManifest::from_envelope(
            &bytes,
            TRUSTED_KEY,
            &policy(inner.state.native_version_code),
        ) {
            Ok(manifest) => manifest,
            Err(error) if error == "ui_release_older_than_native" => {
                inner.clear_offer();
                inner.state.phase = Phase::Idle;
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let candidate = inner
            .store
            .as_ref()
            .ok_or("ui_storage_unavailable")?
            .check_candidate(&manifest);
        match candidate {
            Err(error)
                if matches!(
                    error.as_str(),
                    "ui_release_replay" | "ui_release_quarantined"
                ) =>
            {
                inner.clear_offer();
                inner.state.phase = Phase::Idle;
            }
            Err(error) => return Err(error),
            Ok(()) => {
                let data = manifest.manifest();
                inner.state.available = Some(AvailableRelease {
                    version: data.ui_version.clone(),
                    release_id: data.release_id.clone(),
                    sequence: data.sequence,
                    total_bytes: data.total_size,
                    total_files: data.files.len(),
                });
                let ready = inner
                    .store
                    .as_ref()
                    .ok_or("ui_storage_unavailable")?
                    .load_bundle(
                        manifest.digest(),
                        TRUSTED_KEY,
                        &policy(inner.state.native_version_code),
                    )
                    .is_ok();
                if !ready {
                    // A corrupt, unselected staging result must not prevent a
                    // clean retry. The store always preserves current/lastGood.
                    let _ = inner.store.as_mut().unwrap().garbage_collect(&[]);
                }
                inner.ready = ready;
                inner.state.phase = if ready {
                    Phase::Ready
                } else {
                    Phase::Available
                };
                inner.state.total_bytes = data.total_size;
                inner.state.total_files = data.files.len();
                inner.state.downloaded_bytes = if ready { data.total_size } else { 0 };
                inner.state.completed_files = if ready { data.files.len() } else { 0 };
                inner.candidate = Some(manifest);
            }
        }
        Ok(())
    })
    .await;
    runtime.finish_operation(&operation, result)
}

#[tauri::command]
pub async fn ui_update_download(app: AppHandle, window: WebviewWindow) -> UiResult<UiUpdateState> {
    let runtime = runtime(&app, &window)?;
    let (operation, manifest, mut stage) = {
        let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
        let manifest = inner.candidate.clone().ok_or("ui_update_unavailable")?;
        if matches!(
            inner.state.phase,
            Phase::Checking | Phase::Downloading | Phase::Applying
        ) {
            return Err("ui_update_busy".into());
        }
        let stage = inner
            .store
            .as_ref()
            .ok_or("ui_storage_unavailable")?
            .begin_stage(manifest.clone())?;
        let operation = inner.begin_operation(Phase::Downloading)?;
        inner.state.total_bytes = manifest.manifest().total_size;
        inner.state.total_files = manifest.manifest().files.len();
        inner.state.downloaded_bytes = 0;
        inner.state.completed_files = 0;
        (operation, manifest, stage)
    };
    runtime.emit();
    let result = checked(&operation.cancel, async {
        let client = transport()?;
        let mut files = manifest.manifest().files.iter().cloned();
        let mut pending = JoinSet::new();
        let progress = Arc::new(Mutex::new(BTreeMap::<String, u64>::new()));
        let completed_count = Arc::new(AtomicUsize::new(0));
        let mut completed = 0usize;
        let mut downloaded = 0u64;
        loop {
            while pending.len() < 4 {
                let Some(file) = files.next() else { break };
                let client = client.clone();
                let cancel = operation.cancel.clone();
                let reporter = runtime.clone();
                let reported_operation = operation.clone();
                let progress = progress.clone();
                let completed_count = completed_count.clone();
                let url = asset_url(&manifest.manifest().release_id, &file.path)?;
                pending.spawn(async move {
                    cancel.check()?;
                    let response = client
                        .get(url)
                        .send()
                        .await
                        .map_err(|_| "ui_update_network")?;
                    let path = file.path.clone();
                    let mut report = move |bytes: u64| {
                        let total = {
                            let mut counts = progress.lock().map_err(|_| "ui_update_lock")?;
                            counts.insert(path.clone(), bytes);
                            counts.values().try_fold(0u64, |sum, value| {
                                sum.checked_add(*value).ok_or("ui_download_size")
                            })?
                        };
                        reporter.progress(
                            &reported_operation,
                            completed_count.load(Ordering::Acquire),
                            total,
                        )
                    };
                    let bytes =
                        response_bytes(response, file.size, &cancel, Some(&mut report)).await?;
                    Ok::<_, String>((file, bytes))
                });
            }
            let Some(result) = pending.join_next().await else {
                break;
            };
            let (file, bytes) = result.map_err(|_| "ui_update_network")??;
            operation.cancel.check()?;
            stage.write_file(&file.path, &bytes)?;
            downloaded = downloaded
                .checked_add(bytes.len() as u64)
                .ok_or("ui_asset_integrity")?;
            completed += 1;
            completed_count.store(completed, Ordering::Release);
            runtime.progress(&operation, completed, downloaded)?;
        }
        let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
        if !inner.current_operation(&operation) {
            return Err("ui_update_cancelled".into());
        }
        stage.finish()?;
        let _ = inner
            .store
            .as_mut()
            .ok_or("ui_storage_unavailable")?
            .garbage_collect(&[manifest.digest()]);
        inner.ready = true;
        inner.state.phase = Phase::Ready;
        inner.state.downloaded_bytes = manifest.manifest().total_size;
        inner.state.completed_files = manifest.manifest().files.len();
        Ok(())
    })
    .await;
    runtime.finish_operation(&operation, result)
}

#[tauri::command]
pub fn ui_update_cancel(app: AppHandle, window: WebviewWindow) -> UiResult<UiUpdateState> {
    let runtime = runtime(&app, &window)?;
    let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
    if inner.state.phase == Phase::Applying {
        return Err("ui_update_busy".into());
    }
    if let Some(operation) = inner.operation.take() {
        operation.cancel.cancel();
    }
    inner.state.phase = if inner.ready {
        Phase::Ready
    } else if inner.candidate.is_some() {
        Phase::Available
    } else {
        Phase::Idle
    };
    inner.state.error = None;
    inner.changed();
    let state = inner.state.clone();
    drop(inner);
    runtime.emit();
    Ok(state)
}

#[tauri::command]
pub async fn ui_update_activate(app: AppHandle, window: WebviewWindow) -> UiResult<UiUpdateState> {
    let runtime = runtime(&app, &window)?;
    let preparation = (|| -> UiResult<(Url, u64, UiUpdateState)> {
        let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
        if inner.operation.is_some() || !inner.ready || inner.state.phase != Phase::Ready {
            return Err("ui_update_unavailable".into());
        }
        let manifest = inner.candidate.clone().ok_or("ui_update_unavailable")?;
        let token = random_token()?;
        let code = inner.state.native_version_code;
        let bundle = inner
            .store
            .as_ref()
            .ok_or("ui_storage_unavailable")?
            .load_bundle(manifest.digest(), TRUSTED_KEY, &policy(code))?;
        let generation = Generation::from_bundle(&bundle)?;
        runtime.control.install(generation)?;
        let previous_gate = inner.gate.clone();
        let previous_version = inner.state.current_ui_version.clone();
        let previous_release = inner.state.current_release_id.clone();
        inner.state.current_ui_version = manifest.manifest().ui_version.clone();
        inner.state.current_release_id = Some(manifest.manifest().release_id.clone());
        // Generate both document challenges before arming a persistent trial.
        let transition = runtime.new_transition(&mut inner);
        let activation = transition.and_then(|transition| {
            inner
                .store
                .as_mut()
                .ok_or("ui_storage_unavailable")?
                .begin_trial(&manifest, &token, now_secs(), BOOT_TIMEOUT)?;
            if let Err(error) = runtime
                .control
                .select(Some(&manifest.manifest().release_id))
            {
                let _ = inner.store.as_mut().unwrap().fail_trial(&token);
                return Err(error);
            }
            Ok(transition)
        });
        match activation {
            Ok((url, epoch)) => Ok((url, epoch, inner.state.clone())),
            Err(error) => {
                if let Some(store) = inner.store.as_mut() {
                    if store
                        .state()
                        .ok()
                        .and_then(|state| state.pending)
                        .is_some_and(|trial| trial.boot_token == token)
                    {
                        let _ = store.fail_trial(&token);
                    }
                }
                inner.gate = previous_gate;
                inner.transition = None;
                inner.state.current_ui_version = previous_version;
                inner.state.current_release_id = previous_release;
                inner.state.phase = Phase::Error;
                inner.state.error = Some(error.clone());
                inner.ready = false;
                inner.changed();
                Err(error)
            }
        }
    })();
    runtime.emit();
    let (url, epoch, state) = preparation?;
    if window.navigate(url).is_err() {
        runtime.boot_timeout(epoch);
        return Err("ui_boot_navigation".into());
    }
    runtime.watch_boot(epoch);
    Ok(state)
}

#[tauri::command]
pub fn ui_update_bootstrap_ready(
    app: AppHandle,
    window: WebviewWindow,
    token: String,
) -> UiResult<()> {
    let runtime = runtime(&app, &window)?;
    let url = window.url().map_err(|_| "ui_document_origin")?;
    let target = {
        let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
        let transition = inner.transition.as_ref().ok_or("ui_boot_document")?;
        if token != transition.bootstrap_token || !bootstrap_matches(&url, &token) {
            return Err("ui_boot_document".into());
        }
        let target = document_url(&transition.document_token)?;
        inner.transition = None;
        target
    };
    window
        .navigate(target)
        .map_err(|_| "ui_boot_navigation".into())
}

#[tauri::command]
pub fn ui_update_boot_info(
    app: AppHandle,
    window: WebviewWindow,
    release_id: String,
    document_token: String,
) -> UiResult<BootInfo> {
    let runtime = runtime(&app, &window)?;
    let url = window.url().map_err(|_| "ui_document_origin")?;
    let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
    if !inner.gate.matches(&url, &release_id, &document_token) {
        return Err("ui_boot_document_pending".into());
    }
    // A broken update journal must never take a healthy embedded interface away.
    // Only downloaded executable code needs a durable trial acknowledgement.
    let boot_token = pending_boot_token(&inner)?;
    if boot_token.is_none() {
        inner.gate.acknowledged = true;
        if inner.state.phase == Phase::Applying {
            inner.state.phase = Phase::Idle;
            inner.changed();
        }
    }
    let info = BootInfo {
        release_id,
        boot_token,
    };
    drop(inner);
    runtime.emit();
    Ok(info)
}

#[tauri::command]
pub fn ui_update_confirm_boot(
    app: AppHandle,
    window: WebviewWindow,
    release_id: String,
    boot_token: String,
) -> UiResult<UiUpdateState> {
    let runtime = runtime(&app, &window)?;
    let url = window.url().map_err(|_| "ui_document_origin")?;
    let mut inner = runtime.inner.lock().map_err(|_| "ui_update_lock")?;
    if !inner
        .gate
        .matches(&url, &release_id, &inner.gate.document_token)
    {
        return Err("ui_boot_document".into());
    }
    inner
        .store
        .as_mut()
        .ok_or("ui_storage_unavailable")?
        .confirm_trial(&boot_token, now_secs())?;
    inner.gate.acknowledged = true;
    inner.candidate = None;
    inner.ready = false;
    inner.state.phase = Phase::Idle;
    inner.state.available = None;
    inner.state.error = None;
    inner.changed();
    let state = inner.state.clone();
    drop(inner);
    runtime.emit();
    Ok(state)
}
