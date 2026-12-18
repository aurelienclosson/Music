//! Boot watchdog, transition tokens, origin validation, and bounded HTTP helpers
//! for the Android OTA UI runtime.

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tauri::{webview::PageLoadEvent, AppHandle, Emitter, Manager, Url, WebviewWindow};

use super::super::{
    manifest::{valid_asset_path, UiResult},
    provider::BOOTSTRAP_PREFIX,
};
use super::{
    select_installed, BootGate, Cancellation, Inner, Operation, Phase, Transition, UiRuntime,
    UiUpdateState, BOOT_TIMEOUT, EVENT, FILE_PREFIX, ORIGIN,
};

impl UiRuntime {
    pub(super) fn emit(&self) {
        if let Ok(inner) = self.inner.lock() {
            let _ = self.app.emit_to("main", EVENT, inner.state.clone());
        }
    }

    pub(super) fn state(&self) -> UiResult<UiUpdateState> {
        Ok(self
            .inner
            .lock()
            .map_err(|_| "ui_update_lock")?
            .state
            .clone())
    }

    pub(super) fn page_load(&self, url: &Url, event: PageLoadEvent) {
        if let Ok(mut inner) = self.inner.lock() {
            if document_matches(url, &inner.gate.document_token) {
                inner.gate.finished = event == PageLoadEvent::Finished;
            }
        }
    }

    pub(super) fn progress(&self, operation: &Operation, file: usize, bytes: u64) -> UiResult<()> {
        let mut inner = self.inner.lock().map_err(|_| "ui_update_lock")?;
        if !inner.current_operation(operation) {
            return Err("ui_update_cancelled".into());
        }
        inner.state.downloaded_bytes = inner.state.downloaded_bytes.max(bytes);
        inner.state.completed_files = inner.state.completed_files.max(file);
        inner.changed();
        drop(inner);
        self.emit();
        Ok(())
    }

    pub(super) fn finish_operation(
        &self,
        operation: &Operation,
        result: UiResult<()>,
    ) -> UiResult<UiUpdateState> {
        let mut inner = self.inner.lock().map_err(|_| "ui_update_lock")?;
        if !inner.current_operation(operation) {
            return Ok(inner.state.clone());
        }
        inner.operation = None;
        if let Err(error) = result {
            inner.state.phase = Phase::Error;
            inner.state.error = Some(error);
        }
        inner.changed();
        let state = inner.state.clone();
        drop(inner);
        self.emit();
        Ok(state)
    }

    pub(super) fn new_transition(&self, inner: &mut Inner) -> UiResult<(Url, u64)> {
        let bootstrap_token = random_token()?;
        let document_token = random_token()?;
        self.control.set_bootstrap(&bootstrap_token)?;
        inner.gate = BootGate {
            epoch: inner.gate.epoch.wrapping_add(1),
            release_id: inner
                .state
                .current_release_id
                .clone()
                .unwrap_or_else(|| "embedded".into()),
            document_token: document_token.clone(),
            finished: false,
            acknowledged: false,
        };
        inner.transition = Some(Transition {
            bootstrap_token: bootstrap_token.clone(),
            document_token,
        });
        inner.state.phase = Phase::Applying;
        inner.state.error = None;
        inner.changed();
        let url = Url::parse(&format!("{ORIGIN}{BOOTSTRAP_PREFIX}{bootstrap_token}.html"))
            .map_err(|_| "ui_boot_navigation")?;
        Ok((url, inner.gate.epoch))
    }

    pub(super) fn watch_boot(self: &Arc<Self>, epoch: u64) {
        let runtime = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(BOOT_TIMEOUT)).await;
            runtime.boot_timeout(epoch);
        });
    }

    pub(super) fn boot_timeout(self: &Arc<Self>, epoch: u64) {
        let action = (|| -> UiResult<Option<(Url, u64)>> {
            let mut inner = self.inner.lock().map_err(|_| "ui_update_lock")?;
            if inner.gate.epoch != epoch || inner.gate.acknowledged || !inner.state.supported {
                return Ok(None);
            }
            let mut state = inner.state.clone();
            let store = inner.store.as_mut().ok_or("ui_storage_unavailable")?;
            let journal = store.state()?;
            if let Some(trial) = journal.pending {
                store.fail_trial(&trial.boot_token)?;
            } else if let Some(digest) = journal.current {
                store.reject_current(&digest)?;
            } else {
                return Err("ui_embedded_boot_failed".into());
            }
            select_installed(store, &self.control, &mut state)?;
            inner.state.current_release_id = state.current_release_id;
            inner.state.current_ui_version = state.current_ui_version;
            inner.clear_offer();
            Ok(Some(self.new_transition(&mut inner)?))
        })();
        match action {
            Ok(Some((url, next))) => {
                self.emit();
                if let Some(main) = self.app.get_webview_window("main") {
                    let _ = main.navigate(url);
                }
                self.watch_boot(next);
            }
            Ok(None) => {}
            Err(error) => {
                let recovery_token = if let Ok(mut inner) = self.inner.lock() {
                    if inner.gate.epoch == epoch {
                        inner.state.phase = Phase::Error;
                        inner.state.error = Some(error);
                        inner.changed();
                        Some(inner.gate.document_token.clone())
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(token) = recovery_token {
                    if self.control.set_recovery(&token).is_ok() {
                        if let (Some(main), Ok(url)) = (
                            self.app.get_webview_window("main"),
                            Url::parse(&format!("{ORIGIN}{BOOTSTRAP_PREFIX}{token}.html")),
                        ) {
                            let _ = main.navigate(url);
                        }
                    }
                }
                self.emit();
            }
        }
    }
}

pub(super) fn runtime(app: &AppHandle, window: &WebviewWindow) -> UiResult<Arc<UiRuntime>> {
    if window.label() != "main" || !is_app_url(&window.url().map_err(|_| "ui_document_origin")?) {
        return Err("ui_document_origin".into());
    }
    let runtime = app
        .try_state::<Arc<UiRuntime>>()
        .map(|state| state.inner().clone())
        .ok_or("ui_update_unsupported")?;
    if !runtime.state()?.supported {
        return Err("ui_update_unsupported".into());
    }
    Ok(runtime)
}

fn is_app_url(url: &Url) -> bool {
    url.scheme() == "http"
        && url.host_str() == Some("tauri.localhost")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

pub(super) fn pending_boot_token(inner: &Inner) -> UiResult<Option<String>> {
    if inner.state.current_release_id.is_none() {
        return Ok(None);
    }
    Ok(inner
        .store
        .as_ref()
        .ok_or("ui_storage_unavailable")?
        .state()?
        .pending
        .as_ref()
        .map(|trial| trial.boot_token.clone()))
}

pub(super) fn document_matches(url: &Url, token: &str) -> bool {
    if !is_app_url(url) || url.path().starts_with(BOOTSTRAP_PREFIX) || token.len() != 64 {
        return false;
    }
    let values: Vec<_> = url
        .query_pairs()
        .filter(|(key, _)| key == "__ui_document")
        .collect();
    values.len() == 1 && values[0].1 == token
}

pub(super) fn bootstrap_matches(url: &Url, token: &str) -> bool {
    is_app_url(url)
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path() == format!("{BOOTSTRAP_PREFIX}{token}.html")
}

pub(super) fn document_url(token: &str) -> UiResult<Url> {
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("ui_boot_token".into());
    }
    Url::parse(&format!("{ORIGIN}/?__ui_document={token}")).map_err(|_| "ui_boot_navigation".into())
}

pub(super) fn asset_url(release_id: &str, path: &str) -> UiResult<Url> {
    if release_id.is_empty()
        || release_id.len() > 64
        || !release_id.as_bytes()[0].is_ascii_alphanumeric()
        || !release_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        || !valid_asset_path(path)
    {
        return Err("ui_asset_path".into());
    }
    Url::parse(&format!("{FILE_PREFIX}{release_id}/{path}")).map_err(|_| "ui_asset_path".into())
}

pub(super) fn native_version_code(version: &semver::Version) -> Option<u64> {
    if version.minor >= 1000 || version.patch >= 1000 {
        return None;
    }
    version
        .major
        .checked_mul(1_000_000)?
        .checked_add(version.minor.checked_mul(1000)?)?
        .checked_add(version.patch)
}

pub(super) fn random_token() -> UiResult<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "ui_entropy_unavailable")?;
    use std::fmt::Write;
    let mut token = String::with_capacity(64);
    for byte in bytes {
        let _ = write!(token, "{byte:02x}");
    }
    Ok(token)
}

pub(super) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub(super) fn transport() -> UiResult<reqwest::Client> {
    reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(10))
        .gzip(false)
        .brotli(false)
        .zstd(false)
        .user_agent("SeaowMusic-Android-UI/1")
        .build()
        .map_err(|_| "ui_update_network".into())
}

pub(super) async fn response_bytes(
    mut response: reqwest::Response,
    limit: u64,
    cancel: &Cancellation,
    mut progress: Option<&mut (dyn FnMut(u64) -> UiResult<()> + Send)>,
) -> UiResult<Vec<u8>> {
    if !response.status().is_success() {
        return Err("ui_update_http".into());
    }
    if response
        .content_length()
        .is_some_and(|length| length > limit)
    {
        return Err("ui_download_size".into());
    }
    let mut bytes = Vec::new();
    let mut reported = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|_| "ui_update_network")? {
        cancel.check()?;
        if bytes.len() as u64 + chunk.len() as u64 > limit {
            return Err("ui_download_size".into());
        }
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 - reported >= 64 * 1024 {
            if let Some(report) = progress.as_mut() {
                report(bytes.len() as u64)?;
            }
            reported = bytes.len() as u64;
        }
    }
    cancel.check()?;
    if let Some(report) = progress.as_mut() {
        report(bytes.len() as u64)?;
    }
    Ok(bytes)
}

pub(super) async fn checked<T>(
    cancel: &Cancellation,
    future: impl std::future::Future<Output = UiResult<T>>,
) -> UiResult<T> {
    let notified = cancel.notify.notified();
    tokio::pin!(notified);
    notified.as_mut().enable();
    cancel.check()?;
    tokio::select! {
        biased;
        _ = &mut notified => Err("ui_update_cancelled".into()),
        result = tokio::time::timeout(Duration::from_secs(180), future) => result.map_err(|_| "ui_update_timeout".to_owned())?,
    }
}
