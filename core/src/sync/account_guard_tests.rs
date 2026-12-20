//! Unit tests for [`super::AccountSessionGuard`], `.seao` epoch transitions, and v1.0.x migration.

use std::fs;

use hkdf::Hkdf;
use serde_json::json;
use sha2::Sha256;

use super::*;

fn sample_candidate(sapisid: &str, suffix: &str, authuser: &str) -> CandidateCredentials {
    CandidateCredentials {
        cookie_header: format!("SID=sid_{suffix}; SAPISID={sapisid}; __Secure-3PSID=sec_{suffix}"),
        sapisid: None,
        authuser: authuser.into(),
        page_id: None,
        cookie_scope_version: 1,
    }
}

fn verified_profile(account_id: &str, name: &str) -> VerifiedAccountProfile {
    VerifiedAccountProfile {
        account_id: account_id.into(),
        display_name: name.into(),
        avatar_url: Some("https://lh3.googleusercontent.com/a/avatar".into()),
        channel_id: Some("UC1234567890123456789012".into()),
        plan: SubscriptionPlan::Premium,
    }
}

#[test]
fn failed_login_from_signed_out_rolls_back_without_writing_identity_or_rotating_epoch() {
    let dir = std::env::temp_dir().join(format!("seaow_acct_guard_fail_init_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let guard = AccountSessionGuard::open(&dir).unwrap();
    let err = guard
        .verify_and_commit(sample_candidate("sap_bad", "1", "0"), |_| Err("http_401".into()))
        .unwrap_err();
    assert_eq!(err, AccountGuardError::VerificationFailed("http_401".into()));
    assert_eq!(guard.session_epoch(), 0);
    assert!(guard.active_identity().is_none());
    assert!(!dir.join("identity.json").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn same_account_refresh_preserves_seao_vault_while_failed_refresh_rolls_back() {
    let dir = std::env::temp_dir().join(format!("seaow_acct_guard_refresh_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let offline_dir = dir.join("offline");
    fs::create_dir_all(&offline_dir).unwrap();
    let seao_track = offline_dir.join("track_01.seao");
    fs::write(&seao_track, b"encrypted-seao-payload").unwrap();

    let guard = AccountSessionGuard::open(&dir).unwrap();
    let first = guard
        .verify_and_commit(sample_candidate("sap_alice_v1", "v1", "0"), |_| {
            Ok(verified_profile("UC_alice_account_00000001", "Alice Martin"))
        })
        .unwrap();
    assert_eq!(first.transition, AccountTransitionKind::InitialSignIn);
    let alice_key = guard.derive_offline_vault_key().unwrap();
    let disk_before = fs::read(dir.join("identity.json")).unwrap();

    assert!(guard
        .verify_and_commit(sample_candidate("sap_bad", "x", "0"), |_| Err("timeout".into()))
        .is_err());
    assert_eq!(guard.session_epoch(), 1);
    assert_eq!(fs::read(dir.join("identity.json")).unwrap(), disk_before);
    assert!(seao_track.exists());

    let refreshed = guard
        .verify_and_commit(sample_candidate("sap_alice_v2", "v2", "0"), |_| {
            Ok(verified_profile("UC_alice_account_00000001", "Alice Martin"))
        })
        .unwrap();
    assert_eq!(refreshed.transition, AccountTransitionKind::SameAccountRefresh);
    assert!(!refreshed.purge_offline_vault);
    assert_eq!(guard.derive_offline_vault_key().unwrap(), alice_key);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn different_account_switch_and_logout_rotate_epoch_and_purge_seao() {
    let dir = std::env::temp_dir().join(format!("seaow_acct_guard_switch_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let offline_dir = dir.join("offline");
    fs::create_dir_all(&offline_dir).unwrap();
    fs::write(offline_dir.join("alice.seao"), b"alice").unwrap();

    let guard = AccountSessionGuard::open(&dir).unwrap();
    guard
        .verify_and_commit(sample_candidate("sap_a", "a", "0"), |_| {
            Ok(verified_profile("UC_alice_0001", "Alice"))
        })
        .unwrap();
    let key_a = guard.derive_offline_vault_key().unwrap();
    let acct_a = guard.derive_account_id_vault_key().unwrap();

    let sw = guard
        .verify_and_commit(sample_candidate("sap_b", "b", "1"), |_| {
            Ok(verified_profile("UC_bob_000002", "Bob"))
        })
        .unwrap();
    assert_eq!(sw.session_epoch, 2);
    assert!(sw.purge_offline_vault && sw.halt_playback);
    assert_ne!(key_a, guard.derive_offline_vault_key().unwrap());
    assert_ne!(acct_a, guard.derive_account_id_vault_key().unwrap());
    assert_eq!(purge_offline_seao_files(&offline_dir).unwrap(), 1);

    let inflight = guard.stage_candidate(sample_candidate("sap_b2", "b2", "1")).unwrap();
    let logout = guard.sign_out().unwrap();
    assert_eq!(logout.session_epoch, 3);
    assert!(guard.active_identity().is_none() && guard.derive_offline_vault_key().is_none());
    assert_eq!(
        guard
            .commit_staged(inflight, verified_profile("UC_bob_000002", "Bob"))
            .unwrap_err(),
        AccountGuardError::StaleEpoch {
            expected: 2,
            actual: 3
        }
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn legacy_v1_identity_migrates_with_exact_v1_hkdf_salt_and_upgrades_cleanly() {
    let dir = std::env::temp_dir().join(format!("seaow_acct_guard_v1_mig_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let master = [0x42u8; 32];
    fs::write(dir.join("master.key"), master).unwrap();
    fs::write(
        dir.join("identity.json"),
        json!({
            "authuser": "2",
            "page_id": "brand-1045",
            "cookie_header": "SID=s; SAPISID=sap",
            "sapisid": "sap",
            "cookie_scope_version": 0,
            "name": "Aurélien Closson"
        })
        .to_string(),
    )
    .unwrap();

    let guard = AccountSessionGuard::open(&dir).unwrap();
    let hk = Hkdf::<Sha256>::new(Some(b"SEAOW-OFFLINE-ACCOUNT-V2:2:brand-1045"), &master);
    let mut expected = [0u8; 32];
    hk.expand(b"seaow-music-offline-account-key-v2", &mut expected)
        .unwrap();
    assert_eq!(guard.derive_offline_vault_key().unwrap(), expected);

    let upgraded = guard
        .verify_and_commit(
            CandidateCredentials {
                cookie_header: "SID=s; SAPISID=sap".into(),
                sapisid: None,
                authuser: "2".into(),
                page_id: Some("brand-1045".into()),
                cookie_scope_version: 1,
            },
            |_| Ok(verified_profile("UC1234567890123456789012", "Aurélien Closson")),
        )
        .unwrap();
    assert_eq!(upgraded.transition, AccountTransitionKind::SameAccountRefresh);
    assert!(!upgraded.purge_offline_vault);
    assert_eq!(guard.derive_offline_vault_key().unwrap(), expected);
    let persisted: PersistedAccountIdentity =
        serde_json::from_str(&fs::read_to_string(dir.join("identity.json")).unwrap()).unwrap();
    assert_eq!(persisted.account_id, "UC1234567890123456789012");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn innertube_account_menu_parser_verifies_header_and_plan() {
    let menu = json!({
        "actions": [{ "openPopupAction": { "popup": { "multiPageMenuRenderer": {
            "header": { "activeAccountHeaderRenderer": {
                "accountName": { "runs": [{ "text": "Aurélien" }] },
                "channelId": "UCabcdefghijklmnopqrstuv",
                "accountPhoto": { "thumbnails": [{ "url": "https://yt3.ggpht.com/avatar=s108" }] }
            }},
            "sections": [{ "url": "https://www.youtube.com/paid_memberships" }]
        }}}}]
    });
    let p = parse_innertube_account_menu(&menu, "0", None).unwrap();
    assert_eq!(
        (p.account_id.as_str(), p.display_name.as_str(), p.plan),
        ("UCabcdefghijklmnopqrstuv", "Aurélien", SubscriptionPlan::Premium)
    );
    assert!(parse_innertube_account_menu(&json!({ "unauthenticated": true }), "0", None).is_err());
}
