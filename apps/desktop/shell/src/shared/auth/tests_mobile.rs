//! Async unit tests for Android mobile cookie staging, epoch rollback races,
//! offline grace rules, and Google Account `Prénom Nom` resolution (`accounts_list`).

use std::fs;
use std::sync::Arc;

use serde_json::{json, Value};

use super::mobile_verify::MobileCookieOutcome;
use super::*;

fn verified_menu_json(name: &str, channel_id: &str) -> Value {
    json!({
        "actions": [{
            "openPopupAction": {
                "popup": {
                    "multiPageMenuRenderer": {
                        "header": {
                            "activeAccountHeaderRenderer": {
                                "accountName": {"runs": [{"text": name}]},
                                "accountPhoto": {"thumbnails": [{"url": "https://lh3.googleusercontent.com/avatar"}]},
                                "channelId": channel_id
                            }
                        },
                        "sections": [{
                            "multiPageMenuSectionRenderer": {
                                "items": [{
                                    "compactLinkRenderer": {
                                        "navigationEndpoint": {
                                            "urlEndpoint": {"url": "https://www.youtube.com/paid_memberships"}
                                        }
                                    }
                                }]
                            }
                        }]
                    }
                }
            }
        }]
    })
}

#[tokio::test]
async fn mobile_first_login_rolls_back_without_writing_identity_on_failed_or_guest_menu() {
    let dir = std::env::temp_dir().join(format!("seaow-auth-mobile-fail-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());

    let err = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=cand_sap; SID=cand_sid".into(),
            Some("0".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Err("auth_required".to_string()) },
        )
        .await
        .unwrap_err();
    assert_eq!(err, "mobile_auth_unverified");
    assert!(!auth.info().signed_in);
    assert!(auth.info().name.is_empty());
    assert!(auth.session().cookie_header.is_empty());
    assert!(
        !auth.identity_file.exists(),
        "identity.json must not be created on unverified login"
    );

    // Guest menu (empty account name) must also reject and leave no ghost session.
    let guest_err = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=cand_sap; SID=cand_sid".into(),
            Some("0".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Ok(json!({"actions": []})) },
        )
        .await
        .unwrap_err();
    assert_eq!(guest_err, "mobile_auth_unverified");
    assert!(!auth.info().signed_in);
    assert!(!auth.identity_file.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn mobile_first_login_commits_on_single_valid_account_menu() {
    let dir = std::env::temp_dir().join(format!("seaow-auth-mobile-ok-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());

    let auth_probe = Arc::clone(&auth);
    let (info, outcome) = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=valid_sap; SID=valid_sid".into(),
            Some("1".into()),
            Some("brand-1".into()),
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            move || {
                let headers = auth_probe.request_headers();
                let authuser = auth_probe.authuser();
                let page_id = auth_probe.page_id();
                let identity_file = auth_probe.identity_file.clone();
                async move {
                    assert!(
                        headers.is_some(),
                        "staged cookies must be active during account_menu probe"
                    );
                    assert_eq!(authuser, "1");
                    assert_eq!(page_id.as_deref(), Some("brand-1"));
                    assert!(
                        !identity_file.exists(),
                        "identity.json must not be written before verification"
                    );
                    Ok(verified_menu_json("Alice", "UCaaaaaaaaaaaaaaaaaaaaaa"))
                }
            },
        )
        .await
        .unwrap();

    assert!(info.signed_in);
    assert_eq!(info.name, "Alice");
    assert_eq!(info.plan, Plan::Premium);
    assert_eq!(info.channel_id.as_deref(), Some("UCaaaaaaaaaaaaaaaaaaaaaa"));
    assert_eq!(
        outcome,
        MobileCookieOutcome::Verified {
            switched: false,
            purge_offline: false,
            halt_playback: false,
        }
    );
    assert!(auth.identity_file.is_file());
    let saved: SavedIdentity =
        serde_json::from_str(&fs::read_to_string(&auth.identity_file).unwrap()).unwrap();
    assert_eq!(saved.name.as_deref(), Some("Alice"));
    assert_eq!(saved.authuser, "1");
    assert_eq!(saved.page_id.as_deref(), Some("brand-1"));
    assert_eq!(saved.cookie_scope_version, MOBILE_COOKIE_SCOPE_VERSION);

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn mobile_switch_failure_preserves_prior_identity_and_epoch_blocks_post_logout_rollback() {
    let dir =
        std::env::temp_dir().join(format!("seaow-auth-mobile-switch-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());

    let _ = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=sap_a; SID=sid_a".into(),
            Some("0".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Ok(verified_menu_json("Account A", "UCaaaaaaaaaaaaaaaaaaaaaa")) },
        )
        .await
        .unwrap();
    let saved_before = fs::read_to_string(&auth.identity_file).unwrap();

    // Failed switch attempt must roll back to Account A without altering identity.json.
    let switch_err = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=sap_b; SID=sid_b".into(),
            Some("1".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Err("auth_required".to_string()) },
        )
        .await
        .unwrap_err();
    assert_eq!(switch_err, "mobile_auth_unverified");
    assert!(auth.info().signed_in);
    assert_eq!(auth.info().name, "Account A");
    assert_eq!(auth.session().sapisid, "sap_a");
    assert_eq!(
        fs::read_to_string(&auth.identity_file).unwrap(),
        saved_before
    );

    // Concurrent logout while probe is in flight must prevent rollback from resurrecting Account A.
    let (info, outcome) = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=sap_b; SID=sid_b".into(),
            Some("1".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || {
                auth.sign_out_locally();
                async { Err("auth_required".to_string()) }
            },
        )
        .await
        .unwrap();
    assert_eq!(outcome, MobileCookieOutcome::StaleEpoch);
    assert!(!info.signed_in);
    assert!(!auth.info().signed_in);
    assert!(!auth.identity_file.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn mobile_switch_detects_channel_or_name_change_even_when_authuser_and_sapisid_match() {
    let dir = std::env::temp_dir().join(format!("seaow-auth-mobile-brand-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());

    let _ = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=shared_sap; SID=sid".into(),
            Some("0".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Ok(verified_menu_json("Main Channel", "UCaaaaaaaaaaaaaaaaaaaaaa")) },
        )
        .await
        .unwrap();

    let (info, outcome) = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=shared_sap; SID=sid".into(),
            Some("0".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async {
                Ok(verified_menu_json(
                    "Brand Channel",
                    "UCbbbbbbbbbbbbbbbbbbbbbb",
                ))
            },
        )
        .await
        .unwrap();
    assert_eq!(info.name, "Brand Channel");
    assert_eq!(
        outcome,
        MobileCookieOutcome::Verified {
            switched: true,
            purge_offline: true,
            halt_playback: true,
        }
    );

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn mobile_refresh_only_offline_grace_requires_verified_matching_identity() {
    let dir = std::env::temp_dir().join(format!("seaow-auth-mobile-grace-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());

    // Sign in cleanly so identity.json persists verified name + scope.
    let _ = auth
        .verify_and_apply_mobile_cookies(
            "SAPISID=sap_1; SID=sid_1".into(),
            Some("0".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Ok(verified_menu_json("Offline User", "UCcccccccccccccccccccccc")) },
        )
        .await
        .unwrap();

    // Simulate app restart offline: Auth::new restores verified identity.
    let restarted = Auth::new(dir.clone());
    assert_eq!(restarted.info().name, "Offline User");
    let (graced, outcome) = restarted
        .verify_and_apply_mobile_cookies(
            "SAPISID=sap_1; SID=sid_2".into(),
            None,
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            true,
            || async { Err("unreachable".to_string()) },
        )
        .await
        .unwrap();
    assert!(graced.signed_in);
    assert_eq!(graced.name, "Offline User");
    assert_eq!(
        outcome,
        MobileCookieOutcome::Verified {
            switched: false,
            purge_offline: false,
            halt_playback: false,
        }
    );

    // Explicit 401/403 ("auth_required") must NOT receive offline grace.
    let rejected = restarted
        .verify_and_apply_mobile_cookies(
            "SAPISID=sap_1; SID=sid_2".into(),
            None,
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            true,
            || async { Err("auth_required".to_string()) },
        )
        .await
        .unwrap_err();
    assert_eq!(rejected, "mobile_auth_unverified");
    assert!(!restarted.info().signed_in);

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn google_account_full_name_overrides_brand_channel_riyu_and_falls_back_cleanly() {
    let dir = std::env::temp_dir().join(format!(
        "seaow-auth-google-fullname-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());

    let (info, outcome) = auth
        .verify_and_apply_mobile_cookies_with_accounts(
            "SAPISID=sap_riyu; SID=sid_riyu".into(),
            Some("0".into()),
            Some("brand-riyu".into()),
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Ok(verified_menu_json("Riyu", "UCrrrrrrrrrrrrrrrrrrrrrr")) },
            || async {
                Ok(json!({
                    "header": {
                        "googleAccountHeaderRenderer": {
                            "name": { "simpleText": "Aurélien Closson" },
                            "email": { "simpleText": "aurelien@example.com" }
                        }
                    }
                }))
            },
        )
        .await
        .unwrap();
    assert!(info.signed_in);
    assert_eq!(info.name, "Aurélien Closson");
    assert_eq!(
        outcome,
        MobileCookieOutcome::Verified {
            switched: false,
            purge_offline: false,
            halt_playback: false,
        }
    );
    let saved: SavedIdentity =
        serde_json::from_str(&fs::read_to_string(&auth.identity_file).unwrap()).unwrap();
    assert_eq!(saved.name.as_deref(), Some("Aurélien Closson"));

    // Upgrading an older saved "Riyu" session to "Aurélien Closson" on refresh_only must NOT flag switched/purge_offline.
    let dir_upgrade = dir.join("upgrade");
    let auth_upgrade = Auth::new(dir_upgrade.clone());
    let _ = auth_upgrade
        .verify_and_apply_mobile_cookies(
            "SAPISID=sap_up; SID=sid_up".into(),
            Some("0".into()),
            Some("brand-riyu".into()),
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Ok(verified_menu_json("Riyu", "UCrrrrrrrrrrrrrrrrrrrrrr")) },
        )
        .await
        .unwrap();
    assert_eq!(auth_upgrade.info().name, "Riyu");

    let (upgraded_info, upgraded_outcome) = auth_upgrade
        .verify_and_apply_mobile_cookies_with_accounts(
            "SAPISID=sap_up; SID=sid_up".into(),
            None,
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            true,
            || async { Ok(verified_menu_json("Riyu", "UCrrrrrrrrrrrrrrrrrrrrrr")) },
            || async {
                Ok(json!({
                    "googleAccountHeaderRenderer": { "name": { "simpleText": "Aurélien Closson" } }
                }))
            },
        )
        .await
        .unwrap();
    assert_eq!(upgraded_info.name, "Aurélien Closson");
    assert_eq!(
        upgraded_outcome,
        MobileCookieOutcome::Verified {
            switched: false,
            purge_offline: false,
            halt_playback: false,
        }
    );

    // Clean fallback to menu accountName when accounts_list is absent or returns no Google header.
    let auth_fallback = Auth::new(dir.join("fallback"));
    let (fb_info, _) = auth_fallback
        .verify_and_apply_mobile_cookies_with_accounts(
            "SAPISID=sap_fb; SID=sid_fb".into(),
            Some("0".into()),
            None,
            Some(MOBILE_COOKIE_SCOPE_VERSION),
            false,
            || async { Ok(verified_menu_json("Riyu", "UCrrrrrrrrrrrrrrrrrrrrrr")) },
            || async { Ok(json!({ "actions": [] })) },
        )
        .await
        .unwrap();
    assert_eq!(fb_info.name, "Riyu");

    let _ = fs::remove_dir_all(&dir);
}
