//! Unit tests for the Android OTA UI runtime state machine, boot gate,
//! URL challenge validation, and cancellation semantics.

use std::{sync::Arc, time::Duration};

use tauri::{utils::config::WindowConfig, Context, Url, Wry};

use super::lifecycle::*;
use super::super::{manifest::UiResult, provider::BOOTSTRAP_PREFIX};
use super::*;

fn inner() -> Inner {
    Inner {
        state: UiUpdateState {
            supported: true,
            revision: 0,
            phase: Phase::Idle,
            current_ui_version: "1.0.0".into(),
            current_release_id: None,
            native_version: "1.0.0".into(),
            native_version_code: 1000000,
            available: None,
            downloaded_bytes: 0,
            total_bytes: 0,
            completed_files: 0,
            total_files: 0,
            error: None,
        },
        store: None,
        candidate: None,
        ready: false,
        operation: None,
        operation_counter: 0,
        gate: BootGate {
            epoch: 1,
            release_id: "embedded".into(),
            document_token: "a".repeat(64),
            finished: false,
            acknowledged: false,
        },
        transition: None,
    }
}

#[test]
fn context_defers_main_before_any_native_webview_can_request_assets() {
    use tauri::utils::assets::{phf, EmbeddedAssets};
    let mut config = tauri::utils::config::Config::default();
    config.app.windows = vec![WindowConfig {
        label: "main".into(),
        create: true,
        ..Default::default()
    }];
    let assets = Box::new(EmbeddedAssets::new(
        phf::Map {
            key: 0,
            disps: &[],
            entries: &[],
        },
        &[],
        phf::Map {
            key: 0,
            disps: &[],
            entries: &[],
        },
    ));
    let mut context: Context<Wry> = Context::new(
        config,
        assets,
        None,
        None,
        tauri::PackageInfo {
            name: "ui-startup-test".into(),
            version: "1.0.0".parse().unwrap(),
            authors: "",
            description: "",
            crate_name: "ui_startup_test",
        },
        tauri::Pattern::Brownfield,
        tauri::runtime_authority!(Default::default(), Default::default()),
        None,
    );
    let prepared = prepare_context(&mut context);
    assert_eq!(prepared.main.as_ref().unwrap().label, "main");
    assert!(context
        .config()
        .app
        .windows
        .iter()
        .all(|window| !window.create));
    assert_eq!(
        prepared.enabled,
        !cfg!(debug_assertions),
        "a debug development origin cannot execute downloaded release UI"
    );
}

#[test]
fn cancelled_operations_cannot_report_into_a_successor_and_revisions_do_not_regress() {
    let mut inner = inner();
    let first = inner.begin_operation(Phase::Checking).unwrap();
    assert!(inner.current_operation(&first));
    assert!(inner.begin_operation(Phase::Downloading).is_err());
    inner.operation.take().unwrap().cancel.cancel();
    inner.state.phase = Phase::Idle;
    let before = inner.state.revision;
    let second = inner.begin_operation(Phase::Downloading).unwrap();
    assert!(!inner.current_operation(&first));
    assert!(inner.current_operation(&second));
    assert!(inner.state.revision > before);
    inner.state.phase = Phase::Applying;
    assert!(inner.begin_operation(Phase::Checking).is_err());
}

#[test]
fn embedded_boot_can_be_healthy_even_when_update_storage_is_unavailable() {
    let mut inner = inner();
    inner.state.phase = Phase::Error;
    inner.state.error = Some("ui_journal_recovery".into());
    assert_eq!(pending_boot_token(&inner).unwrap(), None);
    inner.state.current_release_id = Some("downloaded".into());
    assert_eq!(
        pending_boot_token(&inner).unwrap_err(),
        "ui_storage_unavailable"
    );
}

#[test]
fn document_gate_rejects_previous_documents_bootstrap_and_remote_origins() {
    let token = "a".repeat(64);
    let gate = BootGate {
        epoch: 2,
        release_id: "second".into(),
        document_token: token.clone(),
        finished: true,
        acknowledged: false,
    };
    assert!(gate.matches(&document_url(&token).unwrap(), "second", &token));
    assert!(!gate.matches(&document_url(&token).unwrap(), "first", &token));
    assert!(!gate.matches(&document_url(&"b".repeat(64)).unwrap(), "second", &token));
    for url in [
        format!("https://evil.test/?__ui_document={token}"),
        format!("http://user@tauri.localhost/?__ui_document={token}"),
        format!("http://tauri.localhost:8080/?__ui_document={token}"),
        format!("{ORIGIN}/?__ui_document={token}&__ui_document={token}"),
        format!("{ORIGIN}{BOOTSTRAP_PREFIX}abc.html?__ui_document={token}"),
    ] {
        assert!(
            !gate.matches(&Url::parse(&url).unwrap(), "second", &token),
            "{url}"
        );
    }
    let mut pending = gate;
    pending.finished = false;
    assert!(!pending.matches(&document_url(&token).unwrap(), "second", &token));
}

#[test]
fn bootstrap_is_a_distinct_exact_local_challenge() {
    let token = "a".repeat(64);
    let url = Url::parse(&format!("{ORIGIN}{BOOTSTRAP_PREFIX}{token}.html")).unwrap();
    assert!(bootstrap_matches(&url, &token));
    assert!(!bootstrap_matches(&url, &"b".repeat(64)));
    assert!(!bootstrap_matches(&document_url(&token).unwrap(), &token));
    assert!(!bootstrap_matches(
        &Url::parse(&format!("{url}?x=1")).unwrap(),
        &token
    ));
}

#[test]
fn files_are_pinned_to_the_immutable_own_host_prefix() {
    let url = asset_url("release-1", "_app/entry/start.A.js").unwrap();
    assert_eq!(
        url.as_str(),
        "https://cdn.seaow.com/updates/android/ui/1/release-1/_app/entry/start.A.js"
    );
    for (release, path) in [
        ("../x", "index.html"),
        ("https://evil.test", "index.html"),
        ("a", "../secret.js"),
        ("a", "https://evil.test/app.js"),
        ("a", "index.html?x=1"),
    ] {
        assert!(asset_url(release, path).is_err());
    }
}

#[test]
fn native_code_and_entropy_are_strict_and_bounded() {
    assert_eq!(
        native_version_code(&"1.0.0".parse().unwrap()),
        Some(1000000)
    );
    assert!(native_version_code(&"1.1000.0".parse().unwrap()).is_none());
    let first = random_token().unwrap();
    let second = random_token().unwrap();
    assert_eq!(first.len(), 64);
    assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(first, second);
}

#[test]
fn public_state_never_serializes_boot_tokens_or_the_private_journal() {
    let state = UiUpdateState {
        supported: true,
        revision: 3,
        phase: Phase::Applying,
        current_ui_version: "2.0.0".into(),
        current_release_id: Some("second".into()),
        native_version: "1.0.0".into(),
        native_version_code: 1000000,
        available: None,
        downloaded_bytes: 0,
        total_bytes: 0,
        completed_files: 0,
        total_files: 0,
        error: None,
    };
    let value = serde_json::to_value(state).unwrap();
    assert_eq!(value["revision"], 3);
    assert_eq!(value["phase"], "applying");
    for key in [
        "bootToken",
        "documentToken",
        "pending",
        "highestAcceptedSequence",
        "quarantined",
    ] {
        assert!(value.get(key).is_none());
    }
}

#[tokio::test]
async fn cancellation_is_not_lost_before_the_waiter_is_registered() {
    let cancel = Cancellation::default();
    cancel.cancel();
    let result = checked(&cancel, async { Ok(1) }).await;
    assert_eq!(result.unwrap_err(), "ui_update_cancelled");
}

#[tokio::test]
async fn cancellation_interrupts_a_waiting_network_operation() {
    let cancel = Arc::new(Cancellation::default());
    let wake = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1)).await;
        wake.cancel();
    });
    let result = checked(&cancel, std::future::pending::<UiResult<()>>()).await;
    assert_eq!(result.unwrap_err(), "ui_update_cancelled");
}
