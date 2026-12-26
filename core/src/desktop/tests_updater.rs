//! Unit and end-to-end loopback tests for the streaming Minisign + SHA-256 Desktop updater
//! (`updater_verify`, `updater`, and all 3 `desktop_update_*` C-ABI ops).

use std::ffi::{CStr, CString};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};

use crate::error::contains_jargon_or_sentinel;
use crate::ffi::{seaow_c_close, seaow_c_free_string, seaow_c_invoke, seaow_c_open};

use super::instance::{release_all_instance_guards, SingleInstanceGuard};
use super::test_singleton_lock;
use super::updater::{reset_status_for_test, set_test_overrides, UpdateTestOverrides};
use super::updater_verify::{
    current_platform_key, decode_minisign_pubkey, is_newer_version, is_pinned_update_url,
    sha256_hex, staged_artifact_paths, verify_file_signature_and_sha256,
    verify_sha256_hex_constant_time, verify_staged_on_disk, ParsedSemVer, UpdaterError,
    SEAOW_DESKTOP_MINISIGN_PUBKEY_B64,
};

const TEST_MINISIGN_PUBKEY_B64: &str =
    "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDUzNDU0MTRGMDAwMTAwMDAKUldSVFJVRlBBQUVBQUsvZ1h1cXBMZ0x6WjYyTEtoQ3pPZ3VTOUc5VDJJaTNJQkJNcmFJd2RNSjMK";
const TEST_SIGNED_PAYLOAD_B64: &str =
    "eyJzY2hlbWEiOjEsInBhY2thZ2UiOiJjb20uc2Vhb3cubXVzaWMiLCJjaGFubmVsIjoiYW5kcm9pZC11aS1zdGFibGUiLCJyZWxlYXNlSWQiOiJ0ZXN0LXJlbGVhc2UtMSIsInNlcXVlbmNlIjoxLCJ1aVZlcnNpb24iOiIxLjAuMSIsIm5hdGl2ZUFwaSI6MSwibWluTmF0aXZlVmVyc2lvbkNvZGUiOjEwMDAwMDAsIm1heE5hdGl2ZVZlcnNpb25Db2RlIjoxMDAwMDAwLCJyZXF1aXJlZENhcGFiaWxpdGllcyI6WyJzZWFvdy11aS12MSJdLCJhc3NldE9yaWdpbiI6Imh0dHA6Ly90YXVyaS5sb2NhbGhvc3QiLCJlbnRyeSI6ImluZGV4Lmh0bWwiLCJmaWxlcyI6W3sicGF0aCI6ImluZGV4Lmh0bWwiLCJzaXplIjo0LCJzaGEyNTYiOiI5Zjg2ZDA4MTg4NGM3ZDY1OWEyZmVhYTBjNTVhZDAxNWEzYmY0ZjFiMmIwYjgyMmNkMTVkNmMxNWIwZjAwYTA4In0seyJwYXRoIjoiX2FwcC9hcHAuanMiLCJzaXplIjo3LCJzaGEyNTYiOiI0ZjU2MDQ1YzI5NTYxN2QwOTQ4NDNkYWY0NmEwYjY2NjQ3MmQ1NjEzZDIzMmI5ZmUzMDIyMjQyNDhlZDRkMzYyIn1dLCJ0b3RhbFNpemUiOjExfQ==";
const TEST_MALFORMED_SIG_B64: &str =
    "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHNlYW93IHRlc3Qga2V5ClJVUlRSVUZQQUFFQUFMOHhBZklub3RNN2pkcnB4ajF0S0ovWndMZTdUQUl6ay9mb0Eva1cxWG1kb2RSUm82QVBxWlRRaHAwaHlzMnIrNmR0THJNQ1kyWG1yMitoNStqSDFRcz0KdHJ1c3RlZCBjb21tZW50OiB0aW1lc3RhbXA6MTc5MzA0MzUzMAlmaWxlOm1hbmlmZXN0LTEuanNvbgpRSTJ3NVpOSHZOOTZKS1c0WlBOWFBTK2JyWmREZmgyZ2ZjNWo5ajZwMzQrQ3Q5YjU5YlZFMm1vM2ozc0xpdWVUeW92SUI5cGczNGV4R3VzNHBXUUN3PT0K";
const TEST_VALID_SIG_B64: &str =
    "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHNlYW93IHRlc3Qga2V5ClJVUlRSVUZQQUFFQUFMOHhBZklub3RNN2pkcnB4ajF0S0ovWndMZTdUQUl6ay9mb0Eva1cxWG1kb2RSUm82QVBxWlRRaHAwaHlzMnIrNmR0THJNQ1kyWG1yMitoNStqSDFRcz0KdHJ1c3RlZCBjb21tZW50OiB0aW1lc3RhbXA6MTc5MzA0MzUzMAlmaWxlOm1hbmlmZXN0LTEuanNvbgpRSTJ3NVpOSHZOOTZKS1c0WlBOWFBTK2JyWmREZmgyZ2ZjNW9jOWo2cDM0K0N0OWI1OWJWRTJtbzNqM3NMaXVlVHlvdklCOXBnMzRleEduczRwV1FDdz09Cg==";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "seaow_desktop_upd_{label}_{}_{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn open_handle(root: &Path) -> usize {
    let local = CString::new(root.join("local").to_string_lossy().as_ref()).unwrap();
    let config = CString::new(root.join("config").to_string_lossy().as_ref()).unwrap();
    let mut err_ptr = std::ptr::null_mut();
    let handle = unsafe { seaow_c_open(local.as_ptr(), config.as_ptr(), &mut err_ptr) };
    if !err_ptr.is_null() {
        unsafe { seaow_c_free_string(err_ptr) };
    }
    assert_ne!(handle, 0);
    handle
}

fn invoke(handle: usize, op: &str, args: Value) -> Value {
    let c_op = CString::new(op).unwrap();
    let c_args = CString::new(args.to_string()).unwrap();
    let ptr = unsafe { seaow_c_invoke(handle, c_op.as_ptr(), c_args.as_ptr()) };
    assert!(!ptr.is_null());
    let text = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
    unsafe { seaow_c_free_string(ptr) };
    serde_json::from_str(&text).unwrap()
}

fn assert_zero_jargon(msg: &str) {
    assert!(!msg.trim().is_empty());
    assert!(
        !contains_jargon_or_sentinel(msg),
        "consumer message leaked jargon or path: {msg:?}"
    );
}

#[test]
fn updater_crypto_pinning_streaming_stage_tamper_purge_and_lock_release_before_spawn() {
    let _lock = test_singleton_lock();
    let _ = release_all_instance_guards();
    reset_status_for_test();

    // SemVer monotonicity & host pinning.
    assert!(is_newer_version("1.0.8", "1.0.9").unwrap());
    assert!(is_newer_version("1.0.9-rc.1", "1.0.9").unwrap());
    assert!(!is_newer_version("1.0.9", "1.0.9").unwrap());
    assert!(!is_newer_version("1.0.9", "1.0.8").unwrap());

    assert!(is_pinned_update_url(
        "https://cdn.seaow.com/updates/release/latest.json"
    ));
    assert!(is_pinned_update_url(
        "https://music.seaow.com/updates/ptb/bin"
    ));
    assert!(!is_pinned_update_url(
        "http://cdn.seaow.com/updates/release/latest.json"
    ));
    assert!(!is_pinned_update_url(
        "https://cdn.seaow.com:8443/updates/release/latest.json"
    ));
    assert!(!is_pinned_update_url(
        "https://evil.example/updates/release/latest.json"
    ));
    assert!(!is_pinned_update_url(
        "https://cdn.seaow.com/updates/../secret"
    ));

    // Production key decodes cleanly; streaming Minisign + SHA-256 verifies & rejects tamper/wrong key.
    assert!(decode_minisign_pubkey(SEAOW_DESKTOP_MINISIGN_PUBKEY_B64).is_ok());
    let payload = STANDARD.decode(TEST_SIGNED_PAYLOAD_B64).unwrap();
    let digest = sha256_hex(&payload);
    assert!(verify_sha256_hex_constant_time(&digest, &digest).is_ok());
    assert!(matches!(
        verify_sha256_hex_constant_time(&digest, "not-hex"),
        Err(UpdaterError::InvalidSha256Format)
    ));
    assert!(matches!(
        verify_sha256_hex_constant_time(&digest, &"0".repeat(64)),
        Err(UpdaterError::Sha256Mismatch { .. })
    ));

    let root = temp_dir("e2e");
    let sig_probe = root.join("probe.bin");
    fs::write(&sig_probe, &payload).unwrap();
    assert!(verify_file_signature_and_sha256(
        &sig_probe,
        TEST_VALID_SIG_B64,
        Some(&digest),
        TEST_MINISIGN_PUBKEY_B64
    )
    .is_ok());
    assert_eq!(
        verify_file_signature_and_sha256(
            &sig_probe,
            TEST_VALID_SIG_B64,
            Some(&digest),
            SEAOW_DESKTOP_MINISIGN_PUBKEY_B64
        ),
        Err(UpdaterError::SignatureMismatch)
    );
    assert_eq!(
        verify_file_signature_and_sha256(
            &sig_probe,
            TEST_MALFORMED_SIG_B64,
            Some(&digest),
            TEST_MINISIGN_PUBKEY_B64
        ),
        Err(UpdaterError::InvalidSignatureEncoding)
    );
    let tampered_probe = root.join("tampered.bin");
    let mut tampered_bytes = payload.clone();
    tampered_bytes[0] ^= 0x01;
    fs::write(&tampered_probe, &tampered_bytes).unwrap();
    assert_eq!(
        verify_file_signature_and_sha256(
            &tampered_probe,
            TEST_VALID_SIG_B64,
            None,
            TEST_MINISIGN_PUBKEY_B64
        ),
        Err(UpdaterError::SignatureMismatch)
    );

    // Local 127.0.0.1 loopback HTTP server serving latest.json + signed payload.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let base_url = format!("http://127.0.0.1:{port}");
    let platform = current_platform_key().to_owned();
    let manifest_body = serde_json::to_vec(&json!({
        "version": "9.9.9",
        "notes": "Stability improvements",
        "platforms": {
            platform: {
                "url": format!("{base_url}/updates/release/9.9.9/seaow-update"),
                "signature": TEST_VALID_SIG_B64,
                "sha256": digest
            }
        }
    }))
    .unwrap();
    let payload_for_srv = payload.clone();

    let server_handle = thread::spawn(move || {
        for _ in 0..4 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req_buf = [0u8; 2048];
            let n = stream.read(&mut req_buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&req_buf[..n]);
            let (content_type, body): (&str, &[u8]) = if req.contains("/latest.json") {
                ("application/json", &manifest_body)
            } else {
                ("application/octet-stream", &payload_for_srv)
            };
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(hdr.as_bytes());
            let _ = stream.write_all(body);
            let _ = stream.flush();
        }
    });

    let handle = open_handle(&root);
    let local_dir = root.join("local");

    assert_eq!(
        invoke(
            handle,
            "desktop_instance_acquire",
            json!({ "localDir": local_dir.to_string_lossy(), "patienceMs": 0 })
        )["data"]["acquired"],
        true
    );
    assert_eq!(
        invoke(handle, "desktop_audio_init", json!({ "simulated": true }))["ok"],
        true
    );
    assert_eq!(
        invoke(
            handle,
            "desktop_audio_load_resolved",
            json!({
                "source": {
                    "trackId": "updAudio001",
                    "isOffline": false,
                    "url": "https://rr1---sn-demo.googlevideo.com/videoplayback?expire=1999999999"
                },
                "durationSecs": 120.0,
                "autoPlay": true
            })
        )["ok"],
        true
    );

    set_test_overrides(Some(UpdateTestOverrides {
        base_url: Some(base_url.clone()),
        pubkey_b64: Some(TEST_MINISIGN_PUBKEY_B64.into()),
        skip_spawn: true,
        spawn_inspector: None,
    }));

    // 0. Installing before any update is staged fails cleanly with localized NotReady copy.
    let not_ready_en = invoke(
        handle,
        "desktop_update_install_and_restart",
        json!({ "lang": "en", "localDir": local_dir.to_string_lossy(), "currentVersion": "2.3.0" }),
    );
    let not_ready_fr = invoke(
        handle,
        "desktop_update_install_and_restart",
        json!({ "lang": "fr", "localDir": local_dir.to_string_lossy(), "currentVersion": "2.3.0" }),
    );
    assert_eq!(not_ready_en["ok"], false);
    assert_eq!(not_ready_fr["ok"], false);
    assert_eq!(not_ready_en["kind"], "InvalidArgument");
    assert_ne!(not_ready_en["message"], not_ready_fr["message"]);
    assert_zero_jargon(not_ready_en["message"].as_str().unwrap());
    assert_zero_jargon(not_ready_fr["message"].as_str().unwrap());

    // 1. Streaming download & verify via live seaow_c_invoke.
    let staged = invoke(
        handle,
        "desktop_update_check_and_stage",
        json!({
            "channel": "release",
            "currentVersion": "2.3.0",
            "localDir": local_dir.to_string_lossy()
        }),
    );
    assert_eq!(staged["ok"], true);
    assert_eq!(staged["data"]["stage"], "ready");
    assert_eq!(staged["data"]["progress"], 1.0);
    assert_eq!(staged["data"]["percent"], 100);
    assert_eq!(staged["data"]["targetVersion"], "9.9.9");
    assert_eq!(staged["data"]["availableVersion"], "9.9.9");
    let staged_path = PathBuf::from(staged["data"]["stagedPath"].as_str().unwrap());
    assert!(staged_path.is_file());
    assert_eq!(
        invoke(handle, "desktop_update_status", json!({}))["data"]["stage"],
        "ready"
    );

    // 2. Tamper 1 byte -> install rejects, purges tampered binary, and KEEPS lock held!
    let mut bytes = fs::read(&staged_path).unwrap();
    bytes[0] ^= 0x01;
    fs::write(&staged_path, &bytes).unwrap();

    let tamper_fr = invoke(
        handle,
        "desktop_update_install_and_restart",
        json!({
            "lang": "fr",
            "localDir": local_dir.to_string_lossy(),
            "currentVersion": "2.3.0"
        }),
    );
    assert_eq!(tamper_fr["ok"], false);
    assert_zero_jargon(tamper_fr["message"].as_str().unwrap());
    assert!(!staged_path.exists());
    assert!(
        SingleInstanceGuard::acquire(&local_dir).is_err(),
        "SingleInstanceGuard must NOT be released when verification fails"
    );

    // 3. Re-stage and PROVE lock is released + audio stopped STRICTLY BEFORE spawn!
    let lock_free_at_spawn = Arc::new(AtomicBool::new(false));
    let lock_free_clone = Arc::clone(&lock_free_at_spawn);
    let local_for_hook = local_dir.clone();
    set_test_overrides(Some(UpdateTestOverrides {
        base_url: Some(base_url),
        pubkey_b64: Some(TEST_MINISIGN_PUBKEY_B64.into()),
        skip_spawn: true,
        spawn_inspector: Some(Arc::new(move |_bin_path, _ver| {
            if let Ok(guard) = SingleInstanceGuard::acquire(&local_for_hook) {
                lock_free_clone.store(true, Ordering::SeqCst);
                drop(guard);
            }
        })),
    }));

    let re_staged = invoke(
        handle,
        "desktop_update_check_and_stage",
        json!({
            "channel": "release",
            "currentVersion": "2.3.0",
            "localDir": local_dir.to_string_lossy()
        }),
    );
    assert_eq!(re_staged["data"]["stage"], "ready");

    let launched = invoke(
        handle,
        "desktop_update_install_and_restart",
        json!({
            "localDir": local_dir.to_string_lossy(),
            "currentVersion": "2.3.0"
        }),
    );
    assert_eq!(launched["ok"], true);
    assert_eq!(launched["data"]["launched"], true);
    assert_eq!(launched["data"]["shouldExit"], true);
    assert_eq!(launched["data"]["targetVersion"], "9.9.9");
    assert!(
        lock_free_at_spawn.load(Ordering::SeqCst),
        "SingleInstanceGuard MUST be released BEFORE spawning the updated binary"
    );
    let audio_after = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(audio_after["data"]["playing"], false);

    set_test_overrides(None);
    reset_status_for_test();
    let _ = release_all_instance_guards();
    let _ = staged_artifact_paths(&local_dir.join("updates"));
    let _ = server_handle.join();
    seaow_c_close(handle);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn updater_semver_2_url_pinning_and_corrupt_version_purge_regressions() {
    // Hardened is_pinned_update_url blocks :443, control-char dot-dot, tabs, empty userinfo @, dot segments.
    for bad in [
        "https://cdn.seaow.com:443/updates/a",
        "https://cdn.seaow.com/updates/release/.\n./ptb/bin",
        "https://cdn.seaow.com/updates/a\tb",
        "https://@cdn.seaow.com/updates/a",
        "https://cdn.seaow.com/updates/./release/bin",
        "HTTPS://cdn.seaow.com/updates/release/bin",
        "\nhttps://cdn.seaow.com/updates/release/bin",
    ] {
        assert!(!is_pinned_update_url(bad), "hostile URL must be rejected: {bad:?}");
    }
    assert!(is_pinned_update_url(
        "https://cdn.seaow.com/updates/release/SeaowMusic_2.4.0_x64-setup.exe"
    ));

    // SemVer 2.0 single-v prefix and numeric pre-release ordering (rc.10 > rc.2).
    assert!(ParsedSemVer::parse("v2.4.0").is_ok());
    assert!(ParsedSemVer::parse("2.4.0").is_ok());
    assert!(ParsedSemVer::parse("vv2.4.0").is_err());
    assert!(ParsedSemVer::parse("+2.4.0").is_err());
    assert!(ParsedSemVer::parse("2.4.0-rc..1").is_err());
    assert!(ParsedSemVer::parse("2.4.0+").is_err());

    assert_eq!(is_newer_version("2.4.0-rc.2", "2.4.0-rc.10"), Ok(true));
    assert_eq!(is_newer_version("2.4.0-rc.10", "2.4.0-rc.2"), Ok(false));
    assert_eq!(is_newer_version("2.4.0-1", "2.4.0-alpha"), Ok(true));
    assert_eq!(is_newer_version("2.4.0-alpha", "2.4.0-alpha.1"), Ok(true));
    assert_eq!(is_newer_version("2.4.0-rc.10", "2.4.0"), Ok(true));

    // Tampered non-SemVer .version file triggers immediate purge of all staged artifacts.
    let root = temp_dir("corrupt_version_purge");
    let updates_dir = root.join("updates");
    fs::create_dir_all(&updates_dir).unwrap();
    let paths = staged_artifact_paths(&updates_dir);
    fs::write(&paths.final_bin, b"staged-binary").unwrap();
    fs::write(&paths.sig_file, b"sig").unwrap();
    fs::write(&paths.sha256_file, b"0".repeat(64)).unwrap();
    fs::write(&paths.version_file, b"not-a-semver!!!").unwrap();

    let err = verify_staged_on_disk(&updates_dir, "2.3.0", SEAOW_DESKTOP_MINISIGN_PUBKEY_B64);
    assert!(matches!(err, Err(UpdaterError::InvalidVersion(_))));
    assert!(!paths.final_bin.exists());
    assert!(!paths.sig_file.exists());
    assert!(!paths.sha256_file.exists());
    assert!(!paths.version_file.exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn updater_allows_verified_cross_channel_switch_and_blocks_same_channel_downgrade() {
    use super::storage::ReleaseChannel;
    use super::updater_verify::{
        evaluate_manifest_for_platform_with_switch, verify_staged_on_disk_for_channel,
        DesktopUpdateManifest, PlatformArtifactEntry,
    };

    let payload = STANDARD.decode(TEST_SIGNED_PAYLOAD_B64).unwrap();
    let payload_sha = sha256_hex(&payload);
    let manifest = DesktopUpdateManifest {
        version: "2.4.10".into(),
        notes: Some("Production build".into()),
        pub_date: None,
        platforms: [(
            current_platform_key().to_owned(),
            PlatformArtifactEntry {
                signature: TEST_VALID_SIG_B64.into(),
                url: "https://cdn.seaow.com/updates/release/2.4.10/seaow-music-linux-x86_64".into(),
                sha256: Some(payload_sha.clone()),
            },
        )]
        .into_iter()
        .collect(),
    };

    // Same-channel downgrade (2.5.0-nightly.1 -> 2.4.10 without channel switch) must return None.
    assert!(evaluate_manifest_for_platform_with_switch(
        &manifest,
        "2.5.0-nightly.1",
        current_platform_key(),
        false,
        None,
    )
    .unwrap()
    .is_none());

    // Cross-channel switch (Nightly 2.5.0-nightly.1 -> Release 2.4.10) is allowed when verified.
    assert!(evaluate_manifest_for_platform_with_switch(
        &manifest,
        "2.5.0-nightly.1",
        current_platform_key(),
        true,
        None,
    )
    .unwrap()
    .is_some());

    // On-disk re-verification accepts cross-channel staged binary and still rejects same-channel downgrade.
    let root = temp_dir("cross_channel_staged");
    let updates_dir = root.join("updates");
    fs::create_dir_all(&updates_dir).unwrap();
    let paths = staged_artifact_paths(&updates_dir);
    fs::write(&paths.final_bin, &payload).unwrap();
    fs::write(&paths.sig_file, TEST_VALID_SIG_B64).unwrap();
    fs::write(&paths.sha256_file, &payload_sha).unwrap();
    fs::write(&paths.version_file, "2.4.10").unwrap();
    fs::write(&paths.channel_file, "release").unwrap();

    let verified = verify_staged_on_disk_for_channel(
        &updates_dir,
        "2.5.0-nightly.1",
        Some(ReleaseChannel::Nightly),
        TEST_MINISIGN_PUBKEY_B64,
    )
    .expect("verified cross-channel switch must pass");
    assert_eq!(verified.version, "2.4.10");
    assert_eq!(verified.channel, Some(ReleaseChannel::Release));

    let rejected_same_channel = verify_staged_on_disk_for_channel(
        &updates_dir,
        "2.5.0-nightly.1",
        Some(ReleaseChannel::Release),
        TEST_MINISIGN_PUBKEY_B64,
    );
    assert!(matches!(rejected_same_channel, Err(UpdaterError::NotReady)));
    let _ = fs::remove_dir_all(&root);
}
