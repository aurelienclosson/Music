//! Regression tests for C-ABI zero-jargon storage/IO error localization, corrupted `.seao`
//! container classification, and shared `Weak<FfiSeaowRuntime>` symlink + `..` canonicalization.

use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::error::{contains_jargon_or_sentinel, BANNED_JARGON_SUBSTRINGS};

use super::c_api::{
    lookup_handle_for_test, seaow_c_close, seaow_c_free_string, seaow_c_invoke, seaow_c_open,
};
use super::runtime::FfiSeaowRuntime;

fn temp_extra_dir(label: &str) -> PathBuf {
    let mut salt = [0u8; 6];
    let _ = getrandom::fill(&mut salt);
    let hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
    std::env::temp_dir().join(format!("seaow-c-api-extra-{label}-{hex}"))
}

fn take_c_string(ptr: *mut c_char) -> String {
    assert!(!ptr.is_null(), "C-ABI returned null string pointer");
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

fn write_signed_in_identity(local_dir: &Path) {
    fs::create_dir_all(local_dir).unwrap();
    fs::write(local_dir.join("master.key"), [0x51u8; 32]).unwrap();
    let legacy = json!({
        "authuser": "0",
        "page_id": null,
        "cookie_header": "SAPISID=test_sap_extra; SID=ok",
        "sapisid": "test_sap_extra",
        "cookie_scope_version": 1,
        "name": "Error Boundary Tester"
    });
    fs::write(local_dir.join("identity.json"), legacy.to_string()).unwrap();
}

#[test]
fn c_invoke_storage_io_and_corrupted_seao_errors_are_zero_jargon_and_localized() {
    let base = temp_extra_dir("io-errors");
    let local_dir = base.join("local");
    let config_dir = base.join("config");
    write_signed_in_identity(&local_dir);

    let c_local = CString::new(local_dir.to_string_lossy().as_ref()).unwrap();
    let c_config = CString::new(config_dir.to_string_lossy().as_ref()).unwrap();
    let mut err_out: *mut c_char = ptr::null_mut();
    let handle = unsafe { seaow_c_open(c_local.as_ptr(), c_config.as_ptr(), &mut err_out) };
    assert_ne!(handle, 0);
    assert!(err_out.is_null());

    // 1. Routine cache miss on read_offline_cover (underlying ENOENT / os error 2).
    let missing_url = "https://lh3.googleusercontent.com/missing_cover_xyz=w544-h544";
    let miss_en = invoke_json(
        handle,
        "read_offline_cover",
        json!({"coverUrl": missing_url, "lang": "en"}),
    );
    let miss_fr = invoke_json(
        handle,
        "read_offline_cover",
        json!({"coverUrl": missing_url, "lang": "fr"}),
    );
    assert_eq!(miss_en["ok"], false);
    assert_eq!(miss_en["kind"], "Runtime");
    assert_eq!(
        miss_en["message"],
        "Unable to access saved files on this device."
    );
    assert_eq!(
        miss_fr["message"],
        "Impossible d'accéder aux fichiers enregistrés sur cet appareil."
    );
    assert_zero_jargon(miss_en["message"].as_str().unwrap());
    assert_zero_jargon(miss_fr["message"].as_str().unwrap());

    let covers_dir = local_dir.join("offline").join("covers");
    fs::create_dir_all(&covers_dir).unwrap();

    // 2. Truncated 10-byte `.seao` cover ("failed to fill whole buffer").
    let trunc_url = "https://lh3.googleusercontent.com/trunc_cover_xyz=w544-h544";
    let trunc_hash = invoke_json(0, "normalize_cover_url", json!({"url": trunc_url}))["data"]
        ["hash"]
        .as_str()
        .unwrap()
        .to_owned();
    fs::write(covers_dir.join(format!("{trunc_hash}.seao")), [0x41u8; 10]).unwrap();
    let trunc_en = invoke_json(
        handle,
        "read_offline_cover",
        json!({"coverUrl": trunc_url, "lang": "en"}),
    );
    let trunc_fr = invoke_json(
        handle,
        "read_offline_cover",
        json!({"coverUrl": trunc_url, "lang": "fr"}),
    );
    assert_eq!(trunc_en["ok"], false);
    assert_eq!(trunc_en["kind"], "Runtime");
    assert_eq!(
        trunc_en["message"],
        "This downloaded track could not be opened. Please download it again."
    );
    assert_eq!(
        trunc_fr["message"],
        "Impossible d'ouvrir ce titre hors ligne. Veuillez le retélécharger."
    );
    assert_zero_jargon(trunc_en["message"].as_str().unwrap());
    assert_zero_jargon(trunc_fr["message"].as_str().unwrap());

    // 3. Corrupted magic 128-byte `.seao` cover ("invalid_magic" -> Runtime, NEVER InvalidArgument).
    let bad_magic_url = "https://lh3.googleusercontent.com/badmagic_cover_xyz=w544-h544";
    let bad_magic_hash =
        invoke_json(0, "normalize_cover_url", json!({"url": bad_magic_url}))["data"]["hash"]
            .as_str()
            .unwrap()
            .to_owned();
    fs::write(
        covers_dir.join(format!("{bad_magic_hash}.seao")),
        [b'X'; 128],
    )
    .unwrap();
    let magic_en = invoke_json(
        handle,
        "read_offline_cover",
        json!({"coverUrl": bad_magic_url, "lang": "en"}),
    );
    let magic_fr = invoke_json(
        handle,
        "read_offline_cover",
        json!({"coverUrl": bad_magic_url, "lang": "fr"}),
    );
    assert_eq!(magic_en["ok"], false);
    assert_eq!(magic_en["kind"], "Runtime");
    assert_eq!(magic_fr["kind"], "Runtime");
    assert_eq!(
        magic_en["message"],
        "This downloaded track could not be opened. Please download it again."
    );
    assert_eq!(
        magic_fr["message"],
        "Impossible d'ouvrir ce titre hors ligne. Veuillez le retélécharger."
    );

    // 4. Unreadable (chmod 000) `.seao` cover on Unix ("Permission denied (os error 13)").
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let denied_url = "https://lh3.googleusercontent.com/denied_cover_xyz=w544-h544";
        let denied_hash =
            invoke_json(0, "normalize_cover_url", json!({"url": denied_url}))["data"]["hash"]
                .as_str()
                .unwrap()
                .to_owned();
        let denied_path = covers_dir.join(format!("{denied_hash}.seao"));
        fs::write(&denied_path, [b'Z'; 128]).unwrap();
        fs::set_permissions(&denied_path, fs::Permissions::from_mode(0o000)).unwrap();
        // Only assert EACCES if not running as root (root bypasses mode 000).
        if fs::File::open(&denied_path).is_err() {
            let denied_en = invoke_json(
                handle,
                "read_offline_cover",
                json!({"coverUrl": denied_url, "lang": "en"}),
            );
            let denied_fr = invoke_json(
                handle,
                "read_offline_cover",
                json!({"coverUrl": denied_url, "lang": "fr"}),
            );
            assert_eq!(denied_en["kind"], "Runtime");
            assert_eq!(
                denied_en["message"],
                "Unable to access saved files on this device."
            );
            assert_eq!(
                denied_fr["message"],
                "Impossible d'accéder aux fichiers enregistrés sur cet appareil."
            );
            assert_zero_jargon(denied_en["message"].as_str().unwrap());
            assert_zero_jargon(denied_fr["message"].as_str().unwrap());
        }
        let _ = fs::set_permissions(&denied_path, fs::Permissions::from_mode(0o600));
    }

    // 5. Unwritable taste.json (directory at taste.json path) -> zero-jargon Storage errors.
    let taste_path = local_dir.join("taste.json");
    let _ = fs::remove_file(&taste_path);
    fs::create_dir_all(&taste_path).unwrap();
    let rec_en = invoke_json(
        handle,
        "taste_record_signal",
        json!({
            "signal": {
                "kind": "completed",
                "track": {"id": "trk_io", "title": "Song", "artist": "Artist", "durationSecs": 180},
                "context": {"hourOfDay": 11}
            },
            "lang": "en"
        }),
    );
    let rec_fr = invoke_json(
        handle,
        "taste_record_signal",
        json!({
            "signal": {
                "kind": "completed",
                "track": {"id": "trk_io", "title": "Song", "artist": "Artist", "durationSecs": 180},
                "context": {"hourOfDay": 11}
            },
            "lang": "fr"
        }),
    );
    let reset_en = invoke_json(handle, "taste_reset", json!({"lang": "en"}));
    let reset_fr = invoke_json(handle, "taste_reset", json!({"lang": "fr"}));

    for (en, fr) in [(rec_en, rec_fr), (reset_en, reset_fr)] {
        assert_eq!(en["ok"], false);
        assert_eq!(en["kind"], "Runtime");
        assert_eq!(
            en["message"],
            "Unable to access saved files on this device."
        );
        assert_eq!(
            fr["message"],
            "Impossible d'accéder aux fichiers enregistrés sur cet appareil."
        );
        assert_zero_jargon(en["message"].as_str().unwrap());
        assert_zero_jargon(fr["message"].as_str().unwrap());
    }

    seaow_c_close(handle);
    let _ = fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn shared_weak_registry_unifies_non_existent_leaf_under_symlink_parent_traversal() {
    use std::os::unix::fs::symlink;

    let base = temp_extra_dir("symdot");
    let branch_a = base.join("branch_a");
    let branch_a_target = branch_a.join("target");
    let branch_b = base.join("branch_b");
    fs::create_dir_all(&branch_a_target).unwrap();
    fs::create_dir_all(&branch_b).unwrap();

    let link_to_target = branch_b.join("link_to_target");
    symlink(&branch_a_target, &link_to_target).unwrap();

    // Neither new_leaf_local nor new_leaf_config exists on disk yet!
    let sym_local = link_to_target.join("..").join("new_leaf_local");
    let sym_config = link_to_target.join("..").join("new_leaf_config");
    let real_local = branch_a.join("new_leaf_local");
    let real_config = branch_a.join("new_leaf_config");
    assert!(!real_local.exists());
    assert!(!real_config.exists());

    // Open via symlink + `..` first, then via canonical branch_a path.
    let c_sym_local = CString::new(sym_local.to_string_lossy().as_ref()).unwrap();
    let c_sym_config = CString::new(sym_config.to_string_lossy().as_ref()).unwrap();
    let c_real_local = CString::new(real_local.to_string_lossy().as_ref()).unwrap();
    let c_real_config = CString::new(real_config.to_string_lossy().as_ref()).unwrap();

    let h_sym = unsafe { seaow_c_open(c_sym_local.as_ptr(), c_sym_config.as_ptr(), ptr::null_mut()) };
    assert_ne!(h_sym, 0);
    assert!(real_local.is_dir(), "OS must create leaf under branch_a");
    assert!(!branch_b.join("new_leaf_local").exists());

    let h_real =
        unsafe { seaow_c_open(c_real_local.as_ptr(), c_real_config.as_ptr(), ptr::null_mut()) };
    assert_ne!(h_real, 0);

    let arc_sym = lookup_handle_for_test(h_sym).expect("sym handle live");
    let arc_real = lookup_handle_for_test(h_real).expect("real handle live");
    assert!(
        Arc::ptr_eq(&arc_sym, &arc_real),
        "symlink/.. pre-creation open and canonical open MUST share exact Arc<FfiSeaowRuntime>"
    );

    // Also verify FfiSeaowRuntime::open directly shares the same Arc.
    let direct = FfiSeaowRuntime::open(
        real_local.to_string_lossy().into_owned(),
        real_config.to_string_lossy().into_owned(),
    )
    .unwrap();
    assert!(Arc::ptr_eq(&arc_sym, &direct));

    // Shared live TasteEngine state across handles without disk reload.
    for _ in 0..3 {
        let res = invoke_json(
            h_sym,
            "taste_record_signal",
            json!({
                "signal": {
                    "kind": "completed",
                    "track": {"id": "sym_trk_1", "title": "Track", "artist": "Artist", "durationSecs": 200},
                    "context": {"hourOfDay": 11}
                }
            }),
        );
        assert_eq!(res["ok"], true);
    }
    let shelf = invoke_json(h_real, "taste_for_you_now", json!({"limit": 8, "hourOfDay": 11}));
    assert_eq!(shelf["ok"], true);
    assert_eq!(shelf["data"][0]["id"], "sym_trk_1");

    drop(arc_sym);
    drop(arc_real);
    drop(direct);
    seaow_c_close(h_sym);
    seaow_c_close(h_real);
    let _ = fs::remove_dir_all(&base);
}
