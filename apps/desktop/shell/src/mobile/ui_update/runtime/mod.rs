//! Android-only orchestration for authenticated UI generations.
//! The main WebView never navigates to a download origin.

mod commands;
mod lifecycle;
#[cfg(test)]
mod tests;

pub use commands::*;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use serde::Serialize;
use tauri::{
    utils::config::WindowConfig, App, AppHandle, Context, Manager, Url, WebviewUrl,
    WebviewWindowBuilder, Wry,
};
use tokio::sync::Notify;

use self::lifecycle::{document_matches, native_version_code, random_token};
use super::{
    manifest::{NativePolicy, UiResult, VerifiedManifest},
    provider::{AssetControl, Generation, VersionedAssets},
    store::UiStore,
};

const ORIGIN: &str = "http://tauri.localhost";
const MANIFEST_URL: &str = "https://cdn.seaow.com/updates/android/ui/1/latest.json";
const FILE_PREFIX: &str = "https://cdn.seaow.com/updates/android/ui/1/";
const TRUSTED_KEY: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../android/ui_update_public_key.txt"));
const CHANNEL: &str = "android-ui-stable";
const PACKAGE: &str = "com.seaow.music";
const CAPABILITIES: &[&str] = &["seaow-ui-v1", "seaow-innertube-v1", "seaow-ext-settings-v1"];
const EVENT: &str = "seaow://ui-update";
const BOOT_TIMEOUT: u64 = 45;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Idle,
    Checking,
    Available,
    Downloading,
    Ready,
    Applying,
    Error,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableRelease {
    pub version: String,
    pub release_id: String,
    pub sequence: u64,
    pub total_bytes: u64,
    pub total_files: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiUpdateState {
    pub supported: bool,
    pub revision: u64,
    pub phase: Phase,
    pub current_ui_version: String,
    pub current_release_id: Option<String>,
    pub native_version: String,
    pub native_version_code: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available: Option<AvailableRelease>,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub completed_files: usize,
    pub total_files: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootInfo {
    pub release_id: String,
    pub boot_token: Option<String>,
}

#[derive(Clone)]
pub struct PreparedUiUpdate {
    main: Option<WindowConfig>,
    control: AssetControl,
    enabled: bool,
}

/// Must be called before Builder.run, while no WebView exists.
pub fn prepare_context(context: &mut Context<Wry>) -> PreparedUiUpdate {
    let main = context
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned();
    for window in &mut context.config_mut().app.windows {
        window.create = false;
    }
    // Seaow Music V1 uses strict external-script-only CSP (`script-src 'self'`),
    // so both embedded and signed OTA UI generations run identically without inline hashes.
    let enabled = !cfg!(debug_assertions);
    let control = AssetControl::default();
    let embedded = context.set_assets(Box::new(EmptyAssets));
    context.set_assets(Box::new(VersionedAssets::new(embedded, control.clone())));
    PreparedUiUpdate {
        main,
        control,
        enabled,
    }
}

struct EmptyAssets;
impl tauri::Assets<Wry> for EmptyAssets {
    fn get(&self, _: &tauri::utils::assets::AssetKey) -> Option<std::borrow::Cow<'_, [u8]>> {
        None
    }
    fn iter(&self) -> Box<tauri::utils::assets::AssetsIter<'_>> {
        Box::new(std::iter::empty())
    }
    fn csp_hashes(
        &self,
        _: &tauri::utils::assets::AssetKey,
    ) -> Box<dyn Iterator<Item = tauri::utils::assets::CspHash<'_>> + '_> {
        Box::new(std::iter::empty())
    }
}

#[derive(Clone, Debug)]
struct BootGate {
    epoch: u64,
    release_id: String,
    document_token: String,
    finished: bool,
    acknowledged: bool,
}

impl BootGate {
    fn matches(&self, url: &Url, release_id: &str, document_token: &str) -> bool {
        self.finished
            && self.release_id == release_id
            && self.document_token == document_token
            && document_matches(url, &self.document_token)
    }
}

struct Transition {
    bootstrap_token: String,
    document_token: String,
}

#[derive(Clone)]
struct Operation {
    id: u64,
    cancel: Arc<Cancellation>,
}

#[derive(Default)]
struct Cancellation {
    cancelled: AtomicBool,
    notify: Notify,
}
impl Cancellation {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }
    fn check(&self) -> UiResult<()> {
        if self.cancelled.load(Ordering::SeqCst) {
            Err("ui_update_cancelled".into())
        } else {
            Ok(())
        }
    }
}

struct Inner {
    state: UiUpdateState,
    store: Option<UiStore>,
    candidate: Option<VerifiedManifest>,
    ready: bool,
    operation: Option<Operation>,
    operation_counter: u64,
    gate: BootGate,
    transition: Option<Transition>,
}

impl Inner {
    fn changed(&mut self) {
        self.state.revision = self.state.revision.saturating_add(1);
    }
    fn clear_offer(&mut self) {
        self.candidate = None;
        self.ready = false;
        self.state.available = None;
        self.state.downloaded_bytes = 0;
        self.state.total_bytes = 0;
        self.state.completed_files = 0;
        self.state.total_files = 0;
    }
    fn current_operation(&self, operation: &Operation) -> bool {
        self.operation.as_ref().is_some_and(|current| {
            current.id == operation.id && Arc::ptr_eq(&current.cancel, &operation.cancel)
        }) && !operation.cancel.cancelled.load(Ordering::SeqCst)
    }
    fn begin_operation(&mut self, phase: Phase) -> UiResult<Operation> {
        if matches!(
            self.state.phase,
            Phase::Checking | Phase::Downloading | Phase::Applying
        ) {
            return Err("ui_update_busy".into());
        }
        self.operation_counter = self.operation_counter.wrapping_add(1);
        let operation = Operation {
            id: self.operation_counter,
            cancel: Arc::default(),
        };
        self.operation = Some(operation.clone());
        self.state.phase = phase;
        self.state.error = None;
        self.changed();
        Ok(operation)
    }
}

struct UiRuntime {
    app: AppHandle,
    control: AssetControl,
    inner: Mutex<Inner>,
}

/// Called from application setup. Selection and private state exist before main.
pub fn setup(app: &mut App<Wry>, prepared: &PreparedUiUpdate) -> UiResult<()> {
    let version = app.package_info().version.to_string();
    let code = native_version_code(&app.package_info().version).unwrap_or(0);
    let entropy = random_token();
    let enabled =
        prepared.enabled && entropy.is_ok() && code > 0 && app.config().identifier == PACKAGE;
    let mut state = UiUpdateState {
        supported: enabled,
        revision: 0,
        phase: Phase::Idle,
        current_ui_version: version.clone(),
        current_release_id: None,
        native_version: version,
        native_version_code: code,
        available: None,
        downloaded_bytes: 0,
        total_bytes: 0,
        completed_files: 0,
        total_files: 0,
        error: None,
    };
    let mut store = if enabled {
        match app
            .path()
            .app_data_dir()
            .map_err(|_| "ui_storage_path".to_owned())
            .map(|root| crate::paths::android_ui_bundles_dir(&root))
            .and_then(|dir| UiStore::open(&dir))
        {
            Ok(mut store) => {
                if store.remove_abandoned_staging().is_err()
                    || store.recover_after_restart().is_err()
                {
                    state.phase = Phase::Error;
                    state.error = Some("ui_journal_recovery".into());
                }
                Some(store)
            }
            Err(_) => {
                state.phase = Phase::Error;
                state.error = Some("ui_storage_unavailable".into());
                None
            }
        }
    } else {
        None
    };
    let mut candidate = None;
    if let Some(store) = store.as_mut() {
        if select_installed(store, &prepared.control, &mut state).is_err() {
            let _ = prepared.control.select(None);
            state.current_ui_version = state.native_version.clone();
            state.current_release_id = None;
            state.phase = Phase::Error;
            state.error = Some("ui_journal_recovery".into());
        }
        if let Ok(prepared) = prepared_candidate(store, code) {
            candidate = prepared;
            if let Some(manifest) = &candidate {
                let data = manifest.manifest();
                state.available = Some(AvailableRelease {
                    version: data.ui_version.clone(),
                    release_id: data.release_id.clone(),
                    sequence: data.sequence,
                    total_bytes: data.total_size,
                    total_files: data.files.len(),
                });
                state.phase = Phase::Ready;
                state.total_bytes = data.total_size;
                state.downloaded_bytes = data.total_size;
                state.total_files = data.files.len();
                state.completed_files = data.files.len();
            }
        }
        let retain: Vec<_> = candidate
            .as_ref()
            .map(|manifest| manifest.digest())
            .into_iter()
            .collect();
        let _ = store.garbage_collect(&retain);
    }
    let gate = BootGate {
        epoch: 1,
        release_id: state
            .current_release_id
            .clone()
            .unwrap_or_else(|| "embedded".into()),
        document_token: entropy.unwrap_or_default(),
        finished: false,
        acknowledged: false,
    };
    let runtime = Arc::new(UiRuntime {
        app: app.handle().clone(),
        control: prepared.control.clone(),
        inner: Mutex::new(Inner {
            state,
            store,
            ready: candidate.is_some(),
            candidate,
            operation: None,
            operation_counter: 0,
            gate,
            transition: None,
        }),
    });
    app.manage(runtime.clone());
    let mut config = prepared.main.clone().ok_or("ui_main_configuration")?;
    config.create = true;
    if enabled {
        config.use_https_scheme = false;
        let token = runtime
            .inner
            .lock()
            .map_err(|_| "ui_update_lock")?
            .gate
            .document_token
            .clone();
        config.url = WebviewUrl::App(format!("?__ui_document={token}").into());
    }
    let observed = runtime.clone();
    WebviewWindowBuilder::from_config(app.handle(), &config)
        .map_err(|_| "ui_main_configuration")?
        .on_page_load(move |_, payload| observed.page_load(payload.url(), payload.event()))
        .build()
        .map_err(|_| "ui_main_creation")?;
    if enabled {
        runtime.watch_boot(1);
    }
    Ok(())
}

fn policy(version_code: u64) -> NativePolicy<'static> {
    NativePolicy {
        package: PACKAGE,
        channel: CHANNEL,
        native_api: 1,
        native_version_code: version_code,
        capabilities: CAPABILITIES,
        asset_origin: ORIGIN,
    }
}

fn prepared_candidate(store: &UiStore, code: u64) -> UiResult<Option<VerifiedManifest>> {
    let mut newest: Option<VerifiedManifest> = None;
    let entries = std::fs::read_dir(store.root().join("bundles")).map_err(|_| "ui_storage_read")?;
    for (index, entry) in entries.enumerate() {
        if index >= 8 {
            return Err("ui_storage_quota".into());
        }
        let entry = entry.map_err(|_| "ui_storage_read")?;
        let digest = entry
            .file_name()
            .into_string()
            .map_err(|_| "ui_bundle_identity")?;
        let Ok(bundle) = store.load_bundle(&digest, TRUSTED_KEY, &policy(code)) else {
            continue;
        };
        if store.check_candidate(&bundle.manifest).is_err() {
            continue;
        }
        if newest.as_ref().is_some_and(|other| {
            other.manifest().sequence == bundle.manifest.manifest().sequence
                && other.digest() != bundle.manifest.digest()
        }) {
            return Err("ui_release_collision".into());
        }
        if newest
            .as_ref()
            .is_none_or(|other| other.manifest().sequence < bundle.manifest.manifest().sequence)
        {
            newest = Some(bundle.manifest);
        }
    }
    Ok(newest)
}

fn select_installed(
    store: &mut UiStore,
    control: &AssetControl,
    state: &mut UiUpdateState,
) -> UiResult<()> {
    for _ in 0..3 {
        let journal = store.state()?;
        let Some(digest) = journal.current else {
            control.select(None)?;
            state.current_release_id = None;
            state.current_ui_version = state.native_version.clone();
            return Ok(());
        };
        match store.load_bundle(&digest, TRUSTED_KEY, &policy(state.native_version_code)) {
            Ok(bundle) => {
                let generation = Generation::from_bundle(&bundle)?;
                control.install(generation)?;
                control.select(Some(&bundle.manifest.manifest().release_id))?;
                state.current_release_id = Some(bundle.manifest.manifest().release_id.clone());
                state.current_ui_version = bundle.manifest.manifest().ui_version.clone();
                return Ok(());
            }
            Err(_) => {
                store.reject_current(&digest)?;
            }
        }
    }
    Err("ui_journal_recovery".into())
}
