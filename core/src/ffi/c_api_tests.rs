//! End-to-end unit tests for the panic-guarded C-ABI JSON bridge (`seaow_c_*`) and shared
//! process-wide `Weak<FfiSeaowRuntime>` registry.

use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::{accept_async, tungstenite::Message};

use crate::error::{contains_jargon_or_sentinel, BANNED_JARGON_SUBSTRINGS};
use crate::offline::seao::write_encrypted_blob;

use super::c_api::{
    encode_error_envelope, lookup_handle_for_test, run_guarded_invoke, seaow_c_close,
    seaow_c_free_string, seaow_c_invoke, seaow_c_open, seaow_c_version,
};
use super::runtime::FfiSeaowRuntime;
use super::runtime_types::FfiCoreError;

fn temp_c_api_dirs(label: &str) -> (PathBuf, PathBuf) {
    let mut salt = [0u8; 6];
    let _ = getrandom::fill(&mut salt);
    let hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
    let base = std::env::temp_dir().join(format!("seaow-c-api-{label}-{hex}"));
    (base.join("sub").join("local"), base.join("sub").join("config"))
}

fn take_c_string(ptr: *mut c_char) -> String {
    assert!(!ptr.is_null(), "C-ABI returned unexpected null string pointer");
    let text = unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .expect("C-ABI string must be valid UTF-8")
        .to_owned();
    unsafe { seaow_c_free_string(ptr) };
    text
}

fn invoke_json(handle: usize, op: &str, args: Value) -> Value {
    let c_op = CString::new(op).unwrap();
    let c_args = CString::new(args.to_string()).unwrap();
    let raw = unsafe { seaow_c_invoke(handle, c_op.as_ptr(), c_args.as_ptr()) };
    serde_json::from_str(&take_c_string(raw)).expect("invoke must return valid JSON")
}

fn assert_zero_jargon(msg: &str) {
    assert!(!msg.trim().is_empty(), "error message must not be empty");
    assert!(
        !contains_jargon_or_sentinel(msg),
        "C-ABI message leaked jargon or sentinel: {msg:?}"
    );
    let lower = msg.to_ascii_lowercase();
    for bad in BANNED_JARGON_SUBSTRINGS {
        assert!(
            !lower.contains(bad),
            "C-ABI message contained banned substring {bad:?}: {msg:?}"
        );
    }
}

fn write_legacy_identity(local_dir: &Path) {
    fs::create_dir_all(local_dir).unwrap();
    fs::write(local_dir.join("master.key"), [0x37u8; 32]).unwrap();
    let legacy = json!({
        "authuser": "0",
        "page_id": null,
        "cookie_header": "SAPISID=super_secret_cookie_value; SID=secret",
        "sapisid": "super_secret_cookie_value",
        "cookie_scope_version": 1,
        "name": "Bridge Tester"
    });
    fs::write(local_dir.join("identity.json"), legacy.to_string()).unwrap();
}

#[test]
fn c_version_returns_crate_version_and_frees_cleanly() {
    let ptr = seaow_c_version();
    assert_eq!(take_c_string(ptr), env!("CARGO_PKG_VERSION"));
}

#[test]
fn c_close_zero_bogus_double_close_and_free_null_are_safe_noops() {
    seaow_c_close(0);
    seaow_c_close(999_999_991);
    seaow_c_close(999_999_991);
    unsafe {
        seaow_c_free_string(ptr::null_mut());
        seaow_c_free_string(ptr::null_mut());
    }
}

#[test]
fn shared_weak_registry_reuses_arc_across_uniffi_and_c_api_and_drops_cleanly() {
    let (local_dir, config_dir) = temp_c_api_dirs("shared");
    let base = local_dir.parent().unwrap().parent().unwrap().to_path_buf();
    write_legacy_identity(&local_dir);

    let local_with_slash = format!("{}/", local_dir.to_string_lossy());
    let config_str = config_dir.to_string_lossy().into_owned();
    let rt_uniffi = FfiSeaowRuntime::open(local_with_slash, config_str.clone()).unwrap();

    // Open through C-ABI using an equivalent non-normalized path (`sub/../sub/local/`).
    let equiv_local = format!(
        "{}/sub/../sub/local/",
        base.to_string_lossy()
    );
    let equiv_config = format!("{config_str}/");
    let c_local = CString::new(equiv_local).unwrap();
    let c_config = CString::new(equiv_config).unwrap();
    let mut err_out: *mut c_char = ptr::dangling_mut::<c_char>();
    let handle = unsafe { seaow_c_open(c_local.as_ptr(), c_config.as_ptr(), &mut err_out) };
    assert_ne!(handle, 0);
    assert!(
        err_out.is_null(),
        "seaow_c_open must clear err_out to null on success"
    );

    let from_table = lookup_handle_for_test(handle).expect("handle must exist in table");
    assert!(
        Arc::ptr_eq(&rt_uniffi, &from_table),
        "UniFFI and C-ABI must share the exact same Arc<FfiSeaowRuntime>"
    );
    drop(from_table);
    assert_eq!(Arc::strong_count(&rt_uniffi), 2);

    // auth_snapshot must never leak raw cookie_header and must not consume handle.
    let snap = invoke_json(handle, "auth_snapshot", json!({}));
    assert_eq!(snap["ok"], true);
    assert_eq!(snap["data"]["signedIn"], true);
    assert_eq!(snap["data"]["fullName"], "Bridge Tester");
    let serialized = snap.to_string();
    assert!(!serialized.contains("cookieHeader"));
    assert!(!serialized.contains("cookie_header"));
    assert!(!serialized.contains("super_secret_cookie_value"));
    assert_eq!(Arc::strong_count(&rt_uniffi), 2);

    // offline_vault_key returns standard 44-char base64 of the 32-byte key.
    let key_env = invoke_json(handle, "offline_vault_key", json!({}));
    assert_eq!(key_env["ok"], true);
    let key_b64 = key_env["data"].as_str().expect("vault key string");
    assert_eq!(key_b64.len(), 44);
    assert_eq!(STANDARD.decode(key_b64).unwrap().len(), 32);

    // Dropping UniFFI Arc leaves handle alive; closing handle drops strong count to 0.
    let weak = Arc::downgrade(&rt_uniffi);
    drop(rt_uniffi);
    assert_eq!(weak.strong_count(), 1);
    seaow_c_close(handle);
    seaow_c_close(handle); // double close must be a safe no-op
    assert_eq!(weak.strong_count(), 0);
    assert!(weak.upgrade().is_none());

    // Calling invoke with a closed handle returns clean InvalidArgument without UB.
    let stale = invoke_json(handle, "auth_snapshot", json!({"lang": "fr"}));
    assert_eq!(stale["ok"], false);
    assert_eq!(stale["kind"], "InvalidArgument");
    assert_zero_jargon(stale["message"].as_str().unwrap());

    // Opening another unrelated runtime prunes the dead Weak entry for `local_dir`.
    let (other_local, other_config) = temp_c_api_dirs("prune");
    let other_base = other_local.parent().unwrap().parent().unwrap().to_path_buf();
    let other_rt = FfiSeaowRuntime::open(
        other_local.to_string_lossy().into_owned(),
        other_config.to_string_lossy().into_owned(),
    )
    .unwrap();
    assert!(
        !FfiSeaowRuntime::registry_contains_key_for_test(
            &local_dir.to_string_lossy(),
            &config_str,
        ),
        "dead Weak entry must be pruned on next open"
    );
    drop(other_rt);

    let _ = fs::remove_dir_all(base);
    let _ = fs::remove_dir_all(other_base);
}

#[cfg(unix)]
#[test]
fn shared_weak_registry_matches_unix_symlink_before_and_after_creation() {
    use std::os::unix::fs::symlink;

    let mut salt = [0u8; 6];
    let _ = getrandom::fill(&mut salt);
    let hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
    let root = std::env::temp_dir().join(format!("seaow-c-api-sym-{hex}"));
    let real_parent = root.join("real");
    let sym_parent = root.join("sym");
    fs::create_dir_all(&real_parent).unwrap();
    symlink(&real_parent, &sym_parent).unwrap();

    // Open BEFORE leaf dirs exist via symlinked ancestor.
    let rt_sym = FfiSeaowRuntime::open(
        sym_parent.join("local").to_string_lossy().into_owned(),
        sym_parent.join("config").to_string_lossy().into_owned(),
    )
    .unwrap();

    // Open AFTER creation via canonical real path with trailing slash.
    let c_local = CString::new(format!("{}/local/", real_parent.to_string_lossy())).unwrap();
    let c_config = CString::new(format!("{}/config/", real_parent.to_string_lossy())).unwrap();
    let mut err_out: *mut c_char = ptr::null_mut();
    let handle = unsafe { seaow_c_open(c_local.as_ptr(), c_config.as_ptr(), &mut err_out) };
    assert_ne!(handle, 0);
    assert!(err_out.is_null());

    let rt_c = lookup_handle_for_test(handle).unwrap();
    assert!(Arc::ptr_eq(&rt_sym, &rt_c));
    drop(rt_c);
    seaow_c_close(handle);
    drop(rt_sym);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn c_open_rejects_null_empty_and_invalid_utf8_with_zero_jargon_err_out() {
    let valid = CString::new("/tmp/seaow-unused").unwrap();
    let empty = CString::new("   ").unwrap();
    let invalid_utf8: [u8; 3] = [0xFF, 0xFE, 0x00];

    let cases: [(*const c_char, *const c_char); 5] = [
        (ptr::null(), valid.as_ptr()),
        (valid.as_ptr(), ptr::null()),
        (empty.as_ptr(), valid.as_ptr()),
        (valid.as_ptr(), empty.as_ptr()),
        (invalid_utf8.as_ptr().cast(), valid.as_ptr()),
    ];

    for (l, c) in cases {
        let mut err_out: *mut c_char = ptr::null_mut();
        let h = unsafe { seaow_c_open(l, c, &mut err_out) };
        assert_eq!(h, 0);
        let parsed: Value = serde_json::from_str(&take_c_string(err_out)).unwrap();
        assert_eq!(parsed["ok"], false);
        assert_eq!(parsed["kind"], "InvalidArgument");
        assert_zero_jargon(parsed["message"].as_str().unwrap());
    }

    // Null err_out must not crash on error.
    let h = unsafe { seaow_c_open(ptr::null(), ptr::null(), ptr::null_mut()) };
    assert_eq!(h, 0);
}

#[test]
fn c_invoke_handles_null_and_invalid_utf8_op_and_args() {
    let fr_args = CString::new(r#"{"lang":"fr"}"#).unwrap();
    let raw_null_op = unsafe { seaow_c_invoke(0, ptr::null(), fr_args.as_ptr()) };
    let env_null_op: Value = serde_json::from_str(&take_c_string(raw_null_op)).unwrap();
    assert_eq!(env_null_op["ok"], false);
    assert_eq!(env_null_op["kind"], "InvalidArgument");
    assert_eq!(
        env_null_op["message"],
        "Cette action n'a pas pu être validée. Veuillez réessayer."
    );
    assert_zero_jargon(env_null_op["message"].as_str().unwrap());

    let bad_utf8: [u8; 3] = [0xFF, 0xFE, 0x00];
    let raw_bad_op = unsafe { seaow_c_invoke(0, bad_utf8.as_ptr().cast(), fr_args.as_ptr()) };
    let env_bad_op: Value = serde_json::from_str(&take_c_string(raw_bad_op)).unwrap();
    assert_eq!(env_bad_op["ok"], false);
    assert_eq!(env_bad_op["kind"], "InvalidArgument");
    assert_zero_jargon(env_bad_op["message"].as_str().unwrap());

    let valid_op = CString::new("eq_presets").unwrap();
    for bad_args_ptr in [
        bad_utf8.as_ptr().cast(),
        c"{bad".as_ptr(),
        c"[1,2,3]".as_ptr(),
    ] {
        let raw = unsafe { seaow_c_invoke(0, valid_op.as_ptr(), bad_args_ptr) };
        let parsed: Value = serde_json::from_str(&take_c_string(raw)).unwrap();
        assert_eq!(parsed["ok"], false);
        assert_eq!(parsed["kind"], "InvalidJson");
        assert_zero_jargon(parsed["message"].as_str().unwrap());
    }

    // Nullable / empty / JSON null args succeed on stateless helpers.
    for ok_args in [ptr::null(), c"".as_ptr(), c"null".as_ptr()] {
        let raw = unsafe { seaow_c_invoke(0, valid_op.as_ptr(), ok_args) };
        let parsed: Value = serde_json::from_str(&take_c_string(raw)).unwrap();
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["data"].as_array().unwrap().len(), 4);
    }
}

#[test]
fn c_invoke_handle_zero_allows_all_11_pure_helpers_and_rejects_runtime_ops() {
    let presets = invoke_json(0, "eq_presets", json!({}));
    assert_eq!(presets["ok"], true);
    assert_eq!(presets["data"].as_array().unwrap().len(), 4);

    let gains = invoke_json(0, "eq_preset_gains", json!({"preset": "bass"}));
    assert_eq!(gains["ok"], true);
    assert_eq!(gains["data"][0], 6.0);

    let clamped = invoke_json(0, "clamp_eq_bands", json!({"bandsDb": [99.0, -50.0, null]}));
    assert_eq!(clamped["ok"], true);
    assert_eq!(clamped["data"].as_array().unwrap().len(), 10);
    assert_eq!(clamped["data"][0]["gainDb"], 12.0);
    assert_eq!(clamped["data"][1]["gainDb"], -12.0);
    assert_eq!(clamped["data"][2]["gainDb"], 0.0);

    let sanitized = invoke_json(
        0,
        "sanitize_audio_settings",
        json!({"quality": "ultra", "crossfadeSeconds": 99, "bandsDb": [1.0, 2.0]}),
    );
    assert_eq!(sanitized["ok"], true);
    assert_eq!(sanitized["data"]["quality"], "high");
    assert_eq!(sanitized["data"]["crossfadeSeconds"], 12);
    assert_eq!(sanitized["data"]["bandsDb"], json!([]));

    let chain = invoke_json(
        0,
        "audio_filter_chain",
        json!({"normalize": true, "bandsDb": [6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]}),
    );
    assert_eq!(chain["ok"], true);
    assert!(chain["data"].as_str().unwrap().contains("lavfi="));

    let loud = invoke_json(
        0,
        "calculate_loudness_gain",
        json!({"integratedLufs": -18.0, "truePeakDb": -2.0, "normalize": true}),
    );
    assert_eq!(loud["ok"], true);
    assert_eq!(loud["data"]["limiterActive"], true);

    let curve = invoke_json(
        0,
        "equal_power_crossfade_curve",
        json!({"durationSeconds": 6, "steps": 5}),
    );
    assert_eq!(curve["ok"], true);
    assert_eq!(curve["data"].as_array().unwrap().len(), 5);

    let allowed = invoke_json(
        0,
        "is_allowed_media_url",
        json!({"url": "https://lh3.googleusercontent.com/abc", "kind": "cover"}),
    );
    assert_eq!(allowed["ok"], true);
    assert_eq!(allowed["data"], true);

    let blocked = invoke_json(
        0,
        "is_allowed_media_url",
        json!({"url": "http://127.0.0.1/evil", "kind": "any"}),
    );
    assert_eq!(blocked["ok"], true);
    assert_eq!(blocked["data"], false);

    let norm = invoke_json(
        0,
        "normalize_cover_url",
        json!({"url": "https://lh3.googleusercontent.com/sample=w120-h120"}),
    );
    assert_eq!(norm["ok"], true);
    assert_eq!(norm["data"]["hash"].as_str().unwrap().len(), 24);

    let pair = invoke_json(
        0,
        "extract_connect_pair_code",
        json!({"raw": "seaow://connect/pair?code=a7b9k2"}),
    );
    assert_eq!(pair["ok"], true);
    assert_eq!(pair["data"], "A7B9K2");

    let dev = invoke_json(0, "sanitize_device_name", json!({"rawName": "My\u{202E}Phone"}));
    assert_eq!(dev["ok"], true);
    assert_eq!(dev["data"], "MyPhone");

    // Stateful op with handle == 0 must fail cleanly in both EN and FR.
    let en = invoke_json(0, "auth_snapshot", json!({"lang": "en"}));
    let fr = invoke_json(0, "auth_snapshot", json!({"lang": "fr"}));
    assert_eq!(en["ok"], false);
    assert_eq!(fr["ok"], false);
    assert_eq!(en["kind"], "InvalidArgument");
    assert_eq!(fr["kind"], "InvalidArgument");
    assert_ne!(en["message"], fr["message"]);
    assert_zero_jargon(en["message"].as_str().unwrap());
    assert_zero_jargon(fr["message"].as_str().unwrap());
}

#[test]
fn c_invoke_unknown_op_and_desktop_seam_localize_fr_and_en() {
    for op in ["definitely_unknown_op", "desktop_unknown_op"] {
        let en = invoke_json(0, op, json!({"lang": "en"}));
        let fr = invoke_json(0, op, json!({"lang": "fr"}));
        assert_eq!(en["ok"], false);
        assert_eq!(fr["ok"], false);
        assert_eq!(en["kind"], "InvalidArgument");
        assert_eq!(fr["kind"], "InvalidArgument");
        assert_ne!(en["message"], fr["message"]);
        assert_zero_jargon(en["message"].as_str().unwrap());
        assert_zero_jargon(fr["message"].as_str().unwrap());
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let en = invoke_json(0, "desktop_storage_paths", json!({"lang": "en"}));
        let fr = invoke_json(0, "desktop_storage_paths", json!({"lang": "fr"}));
        assert_eq!(en["ok"], false);
        assert_eq!(fr["ok"], false);
        assert_eq!(en["kind"], "InvalidArgument");
        assert_eq!(fr["kind"], "InvalidArgument");
        assert_ne!(en["message"], fr["message"]);
        assert_zero_jargon(en["message"].as_str().unwrap());
        assert_zero_jargon(fr["message"].as_str().unwrap());
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let ok = invoke_json(
            0,
            "desktop_storage_paths",
            json!({"ensureDirs": false}),
        );
        assert_eq!(ok["ok"], true);
        assert!(!ok["data"]["localDir"].as_str().unwrap_or("").is_empty());
        assert!(!ok["data"]["configDir"].as_str().unwrap_or("").is_empty());
    }
}

#[test]
fn c_invoke_catches_panics_and_scrubs_all_jargon_and_paths() {
    for lang in ["en", "fr"] {
        let raw = run_guarded_invoke(lang, || -> Result<Value, FfiCoreError> {
            panic!("tokio json .seao failure at /home/alice/secret")
        });
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["ok"], false);
        assert_eq!(parsed["kind"], "Runtime");
        assert_zero_jargon(parsed["message"].as_str().unwrap());
    }
}

#[test]
fn every_ffi_core_error_variant_produces_zero_jargon_en_and_fr_envelopes() {
    let hostile = "ChaCha20-Poly1305 .seao tokio json /tmp/x.json WEB_REMIX SAPISID smart flow";
    let variants: Vec<(FfiCoreError, &str)> = vec![
        (FfiCoreError::SignInRequired { reason: hostile.into() }, "SignInRequired"),
        (FfiCoreError::PremiumRequired { reason: hostile.into() }, "PremiumRequired"),
        (FfiCoreError::AuthRejected { reason: hostile.into() }, "AuthRejected"),
        (FfiCoreError::InvalidArgument { reason: hostile.into() }, "InvalidArgument"),
        (FfiCoreError::InvalidJson { reason: hostile.into() }, "InvalidJson"),
        (FfiCoreError::Network { reason: hostile.into() }, "Network"),
        (FfiCoreError::Crypto { reason: hostile.into() }, "Crypto"),
        (FfiCoreError::Runtime { reason: hostile.into() }, "Runtime"),
    ];

    for (err, expected_kind) in &variants {
        for lang in ["en", "fr"] {
            let parsed: Value = serde_json::from_str(&encode_error_envelope(err, lang)).unwrap();
            assert_eq!(parsed["ok"], false);
            assert_eq!(parsed["kind"], *expected_kind);
            assert_zero_jargon(parsed["message"].as_str().unwrap());
        }
    }

    // Preserve Last.fm wrong-credentials FR copy and page_unavailable FR/EN copy.
    let lfm_bad = FfiCoreError::AuthRejected {
        reason: "Incorrect Last.fm username or password.".into(),
    };
    let lfm_fr: Value = serde_json::from_str(&encode_error_envelope(&lfm_bad, "fr")).unwrap();
    assert_eq!(lfm_fr["message"], "Identifiants Last.fm incorrects.");

    let unavail = FfiCoreError::Runtime {
        reason: "page_unavailable".into(),
    };
    let unavail_en: Value = serde_json::from_str(&encode_error_envelope(&unavail, "en")).unwrap();
    let unavail_fr: Value = serde_json::from_str(&encode_error_envelope(&unavail, "fr")).unwrap();
    assert_eq!(unavail_en["message"], "This content is unavailable right now.");
    assert_eq!(unavail_fr["message"], "Ce contenu est indisponible pour le moment.");
}

#[test]
fn c_invoke_taste_offline_cover_lastfm_and_together_ws_object_events() {
    let (local_dir, config_dir) = temp_c_api_dirs("stateful");
    let base = local_dir.parent().unwrap().parent().unwrap().to_path_buf();
    write_legacy_identity(&local_dir);

    let c_local = CString::new(local_dir.to_string_lossy().as_ref()).unwrap();
    let c_config = CString::new(config_dir.to_string_lossy().as_ref()).unwrap();
    let mut err_out: *mut c_char = ptr::null_mut();
    let handle = unsafe { seaow_c_open(c_local.as_ptr(), c_config.as_ptr(), &mut err_out) };
    assert_ne!(handle, 0);
    assert!(err_out.is_null());

    // Offline cover decryption returns base64 + mimeType.
    let cover_url = "https://lh3.googleusercontent.com/c-api-cover=w544-h544";
    let norm = invoke_json(0, "normalize_cover_url", json!({"url": cover_url}));
    let cover_hash = norm["data"]["hash"].as_str().unwrap();
    let key_b64 = invoke_json(handle, "offline_vault_key", json!({}))["data"]
        .as_str()
        .unwrap()
        .to_owned();
    let key_bytes: [u8; 32] = STANDARD.decode(&key_b64).unwrap().try_into().unwrap();
    let covers_dir = local_dir.join("offline").join("covers");
    fs::create_dir_all(&covers_dir).unwrap();
    let raw_jpg = b"\xFF\xD8\xFF\xE0seaow-cover-bytes";
    write_encrypted_blob(
        &covers_dir.join(format!("{cover_hash}.seao")),
        &key_bytes,
        raw_jpg,
        "image/jpeg",
    )
    .unwrap();
    let cover_res = invoke_json(handle, "read_offline_cover", json!({"coverUrl": cover_url}));
    assert_eq!(cover_res["ok"], true);
    assert_eq!(cover_res["data"]["mimeType"], "image/jpeg");
    assert_eq!(
        STANDARD
            .decode(cover_res["data"]["bytesBase64"].as_str().unwrap())
            .unwrap(),
        raw_jpg
    );

    // TasteEngine: record signal, rank, pick_next, rerank, for_you_now, reset.
    let track_a = json!({"id": "trk_a", "title": "Voyager", "artist": "Daft Punk", "durationSecs": 227});
    let track_b = json!({"id": "trk_b", "title": "Harder", "artist": "Daft Punk", "durationSecs": 224});
    for _ in 0..3 {
        let rec = invoke_json(
            handle,
            "taste_record_signal",
            json!({"signal": {"kind": "completed", "track": track_a, "context": {"hourOfDay": 10}}}),
        );
        assert_eq!(rec["ok"], true);
    }
    let ranked = invoke_json(
        handle,
        "taste_rank_queue",
        json!({"candidates": [track_b, track_a], "hourOfDay": 10}),
    );
    assert_eq!(ranked["ok"], true);
    assert_eq!(ranked["data"][0]["id"], "trk_a");

    let picked = invoke_json(
        handle,
        "taste_pick_next",
        json!({"candidates": [track_b, track_a], "currentTrackId": "trk_b", "hourOfDay": 10}),
    );
    assert_eq!(picked["ok"], true);
    assert_eq!(picked["data"]["id"], "trk_a");

    let shelf = invoke_json(handle, "taste_for_you_now", json!({"limit": 8, "hourOfDay": 10}));
    assert_eq!(shelf["ok"], true);
    assert_eq!(shelf["data"][0]["id"], "trk_a");
    assert_eq!(invoke_json(handle, "taste_reset", json!({}))["ok"], true);

    // Last.fm status & Together short-code generation/derivation.
    let lfm = invoke_json(handle, "lastfm_status", json!({}));
    assert_eq!(lfm["ok"], true);
    assert_eq!(lfm["data"]["connected"], false);

    let short_code = invoke_json(handle, "generate_together_short_code", json!({}));
    assert_eq!(short_code["ok"], true);
    let derived = invoke_json(
        handle,
        "derive_together_short_code",
        json!({"rawCode": short_code["data"].as_str().unwrap()}),
    );
    assert_eq!(derived["ok"], true);
    assert!(!derived["data"]["roomId"].as_str().unwrap().is_empty());

    // Loopback Together WS verifies events are returned as JSON objects (zero double-encoding).
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let relay = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let (s1, _) = listener.accept().unwrap();
            s1.set_nonblocking(true).unwrap();
            let ws = accept_async(tokio::net::TcpStream::from_std(s1).unwrap())
                .await
                .unwrap();
            let (mut sink, mut stream) = ws.split();
            if let Some(Ok(Message::Binary(bin))) = stream.next().await {
                let _ = sink.send(Message::Binary(bin)).await;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        });
    });

    let room_id = derived["data"]["roomId"].as_str().unwrap().to_owned();
    let room_key_b64 = derived["data"]["roomKeyBase64url"]
        .as_str()
        .unwrap()
        .to_owned();
    let start = invoke_json(
        handle,
        "together_ws_start",
        json!({
            "roomSession": {
                "roomId": room_id,
                "roomKeyBase64url": room_key_b64,
                "localSenderId": "peer_1",
                "role": "leader",
                "relayOverride": format!("ws://{addr}"),
                "allowLocalhost": true
            }
        }),
    );
    assert_eq!(start["ok"], true);

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut saw_connected_object = false;
    while Instant::now() < deadline && !saw_connected_object {
        let polled = invoke_json(handle, "together_ws_poll_events", json!({}));
        assert_eq!(polled["ok"], true);
        for ev in polled["data"].as_array().unwrap() {
            assert!(
                ev.is_object(),
                "together_ws_poll_events elements must be JSON objects, not strings: {ev:?}"
            );
            if ev.get("event").and_then(Value::as_str) == Some("connected") {
                saw_connected_object = true;
            }
        }
        if !saw_connected_object {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    assert!(saw_connected_object, "must observe connected event object");
    assert_eq!(invoke_json(handle, "together_ws_stop", json!({}))["ok"], true);
    let _ = relay.join();

    // Additional stateful ops: taste_rerank_search, offline_snapshot/remove/purge,
    // note_playback_failure, connect_ws_poll_events, playlist_set_cover MIME guard, sign_out.
    let rerank = invoke_json(
        handle,
        "taste_rerank_search",
        json!({
            "results": {
                "top": null,
                "entries": [{"kind": "track", "id": "trk_a", "title": "Voyager", "artist": "Daft Punk"}]
            },
            "hourOfDay": 10
        }),
    );
    assert_eq!(rerank["ok"], true);
    assert_eq!(rerank["data"]["entries"][0]["id"], "trk_a");

    assert_eq!(invoke_json(handle, "offline_snapshot", json!({}))["ok"], true);
    assert_eq!(invoke_json(handle, "remove_offline_track", json!({"id": "trk_a"}))["ok"], true);
    assert_eq!(
        invoke_json(handle, "remove_offline_collection", json!({"id": "PL123"}))["ok"],
        true
    );
    assert_eq!(invoke_json(handle, "purge_offline", json!({}))["ok"], true);
    assert_eq!(invoke_json(handle, "note_playback_failure", json!({"id": "trk_a"}))["ok"], true);
    assert_eq!(invoke_json(handle, "connect_ws_poll_events", json!({}))["data"], json!([]));

    let bad_mime = invoke_json(
        handle,
        "playlist_set_cover",
        json!({"playlistId": "PL1234567890", "bytesBase64": "AAAA", "mimeType": "image/svg+xml"}),
    );
    assert_eq!(bad_mime["ok"], false);
    assert_eq!(bad_mime["kind"], "InvalidArgument");
    assert_zero_jargon(bad_mime["message"].as_str().unwrap());

    let signed_out = invoke_json(handle, "sign_out", json!({}));
    assert_eq!(signed_out["ok"], true);
    assert_eq!(signed_out["data"]["haltPlayback"], true);
    assert_eq!(
        invoke_json(handle, "auth_snapshot", json!({}))["data"]["signedIn"],
        false
    );

    seaow_c_close(handle);
    let _ = fs::remove_dir_all(base);
}
