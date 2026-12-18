//! Unit tests for authentication state, HKDF offline keys, SAPISIDHASH,
//! Google auth navigation allowlists, epoch races, and mobile verification.

use std::fs;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tauri::Url;

use super::account::*;
use super::cookies::*;
use super::mobile_verify::*;
use super::*;

#[test]
fn android_legacy_cookie_migration_preserves_account_but_never_restores_merged_credentials() {
    let saved: SavedIdentity = serde_json::from_str(
        r#"{"authuser":"2","page_id":"brand-page","cookie_header":"SAPISID=yt; GOOGLE_ONLY=private","sapisid":"yt"}"#,
    )
    .unwrap();
    let mobile = restored_identity(saved.clone(), true);
    assert_eq!(mobile.authuser, "2");
    assert_eq!(mobile.page_id.as_deref(), Some("brand-page"));
    assert!(!mobile.signed_in);
    let desktop = restored_identity(saved, false);
    assert!(desktop.signed_in);
}

#[test]
fn trusted_auth_navigation_rejects_lookalikes_and_http() {
    assert!(is_trusted_auth_navigation(
        &Url::parse("https://accounts.google.com/ServiceLogin").unwrap()
    ));
    assert!(is_trusted_auth_navigation(
        &Url::parse("https://music.youtube.com/").unwrap()
    ));
    for bad in [
        "http://accounts.google.com/",
        "https://evilgoogle.com/",
        "https://notyoutube.com/",
        "https://accounts.google.com:8443/",
        "https://user:pass@accounts.google.com/",
    ] {
        assert!(!is_trusted_auth_navigation(&Url::parse(bad).unwrap()), "{bad}");
    }
}

#[test]
fn offline_key_is_high_entropy_hkdf_and_unique_per_installation_and_account() {
    let dir1 = std::env::temp_dir().join(format!("seaow-auth-hkdf-1-{}", std::process::id()));
    let dir2 = std::env::temp_dir().join(format!("seaow-auth-hkdf-2-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir1);
    let _ = fs::remove_dir_all(&dir2);

    let auth1 = Auth::new(dir1.clone());
    let auth2 = Auth::new(dir2.clone());
    assert!(auth1.offline_key().is_none(), "signed out has no offline key");

    auth1.set_session(Session {
        signed_in: true,
        plan: Plan::Premium,
        authuser: "0".into(),
        ..Session::default()
    });
    auth2.set_session(Session {
        signed_in: true,
        plan: Plan::Premium,
        authuser: "0".into(),
        ..Session::default()
    });
    let k1 = auth1.offline_key().unwrap();
    let k2 = auth2.offline_key().unwrap();
    assert_ne!(k1, k2, "different installations must derive independent 256-bit keys");

    auth1.set_identity("1".into(), None);
    let k1_other_user = auth1.offline_key().unwrap();
    assert_ne!(k1, k1_other_user, "different accounts must derive distinct keys");

    // Reloading from the same installation directory recovers the exact same key.
    let auth1_reloaded = Auth::new(dir1.clone());
    auth1_reloaded.set_session(Session {
        signed_in: true,
        plan: Plan::Premium,
        authuser: "1".into(),
        ..Session::default()
    });
    assert_eq!(auth1_reloaded.offline_key().unwrap(), k1_other_user);

    let _ = fs::remove_dir_all(&dir1);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn mobile_cookie_headers_are_bounded_and_cannot_inject_other_headers() {
    assert!(valid_mobile_cookie_header("SAPISID=youtube; SID=ok"));
    for header in [
        "",
        "SAPISID=ok\r\nAuthorization: other",
        "SAPISID=ok\0",
        "SAPISID=ok\t",
    ] {
        assert!(!valid_mobile_cookie_header(header));
    }
    assert!(!valid_mobile_cookie_header(&"x".repeat(65_537)));
}

#[test]
fn sapisid_hash_is_sha1_of_time_cookie_and_origin() {
    let expected = {
        let d = Sha1::digest(b"1 abc https://music.youtube.com");
        d.iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    assert_eq!(sapisid_hash(1, "abc", ORIGIN), expected);
}

#[test]
fn plan_classification_works_for_premium_and_free() {
    let prem = json!({"sections": [{"items": [{"navigationEndpoint": {"urlEndpoint": {"url": "https://www.youtube.com/paid_memberships"}}}]}]});
    assert_eq!(classify_plan(&prem).0, Plan::Premium);
    let free = json!({"items": [{"navigationEndpoint": {"urlEndpoint": {"url": "https://music.youtube.com/musicpremium"}}}]});
    assert_eq!(classify_plan(&free).0, Plan::Free);
}

#[test]
fn identity_comes_from_the_header() {
    let menu = json!({"x": {"activeAccountHeaderRenderer": {"accountName": {"runs": [{"text": "Alex"}]},
        "accountPhoto": {"thumbnails": [{"url": "https://a/small"}, {"url": "https://a/big"}]}}}});
    assert_eq!(
        account_identity(&menu),
        ("Alex".to_owned(), Some("https://a/big".to_owned()))
    );
}

#[test]
fn switching_identity_or_signing_out_forgets_the_previous_public_channel() {
    let dir =
        std::env::temp_dir().join(format!("seaow-auth-channel-switch-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());
    let channel = "UCabcdefghijklmnopqrstuv";
    auth.set_session(Session {
        signed_in: true,
        channel_id: Some(channel.into()),
        ..Session::default()
    });
    auth.set_identity("0".into(), None);
    assert_eq!(auth.info().channel_id.as_deref(), Some(channel));
    auth.set_identity("0".into(), Some("brand-page".into()));
    assert_eq!(auth.info().channel_id, None);
    auth.sign_out_locally();
    assert!(!auth.info().signed_in);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn auth_navigation_extracts_authuser_across_google_and_youtube() {
    let google_chooser =
        Url::parse("https://accounts.google.com/AccountChooser?service=youtube&authuser=0")
            .unwrap();
    assert_eq!(
        extract_authuser_from_url(&google_chooser),
        (Some("0".to_string()), None)
    );
    let spoof = Url::parse("https://evilgoogle.com/?authuser=9").unwrap();
    assert_eq!(extract_authuser_from_url(&spoof), (None, None));
    assert!(is_trusted_auth_navigation(
        &Url::parse("about:blank").unwrap()
    ));
    assert!(is_trusted_auth_navigation(
        &Url::parse("https://accounts.google.fr/v3/signin").unwrap()
    ));
    assert!(is_trusted_auth_navigation(
        &Url::parse("https://consent.google.co.uk/m").unwrap()
    ));
    assert!(!is_trusted_auth_navigation(
        &Url::parse("https://google.com.evil.com/").unwrap()
    ));
    assert!(!is_trusted_auth_navigation(
        &Url::parse("https://accounts.google.evil.com/").unwrap()
    ));
    assert!(!is_trusted_auth_navigation(
        &Url::parse("http://accounts.google.com/").unwrap()
    ));
}

#[test]
fn mobile_cookie_header_extracts_sapisid_and_fallback() {
    assert_eq!(
        sapisid_from_header("SID=1; SAPISID=abc/123; HSID=2"),
        Some("abc/123".to_string())
    );
    assert_eq!(
        sapisid_from_header("SID=1; __Secure-3PAPISID=sec_456; HSID=2"),
        Some("sec_456".to_string())
    );
    assert_eq!(sapisid_from_header("SID=1; HSID=2"), None);
}

#[test]
fn switching_signed_in_identity_clears_profile_and_flags_pending_switch() {
    let dir =
        std::env::temp_dir().join(format!("seaow-auth-pending-switch-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());
    auth.set_session(Session {
        signed_in: true,
        plan: Plan::Premium,
        name: "Account A".into(),
        avatar: Some("https://example.test/a.jpg".into()),
        channel_id: Some("UCabcdefghijklmnopqrstuv".into()),
        cookie_header: "SAPISID=same".into(),
        sapisid: "same".into(),
        authuser: "0".into(),
        page_id: None,
        cookie_scope_version: 0,
        identity_switched_pending: false,
    });
    auth.set_identity("1".into(), None);
    let s = auth.session();
    assert_eq!(s.authuser, "1");
    assert_eq!(s.plan, Plan::Unknown);
    assert!(s.name.is_empty());
    assert!(s.avatar.is_none());
    assert!(s.channel_id.is_none());
    assert!(s.identity_switched_pending);

    let before_epoch = auth.session_epoch.load(Ordering::SeqCst);
    auth.sign_out_locally();
    assert!(auth.session_epoch.load(Ordering::SeqCst) > before_epoch);
    assert!(!auth.info().signed_in);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn epoch_guarded_session_and_file_commits_reject_post_logout_resurrection() {
    let dir = std::env::temp_dir().join(format!("seaow-auth-epoch-race-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let auth = Auth::new(dir.clone());
    auth.set_session(Session {
        signed_in: true,
        plan: Plan::Premium,
        name: "User".into(),
        cookie_header: "SAPISID=secret".into(),
        sapisid: "secret".into(),
        authuser: "0".into(),
        ..Session::default()
    });

    let inflight_epoch = auth.session_epoch.load(Ordering::SeqCst);
    auth.sign_out_locally();
    assert!(!auth.info().signed_in);

    let stale_saved = SavedIdentity {
        authuser: "0".into(),
        page_id: None,
        cookie_header: Some("SAPISID=secret".into()),
        sapisid: Some("secret".into()),
        cookie_scope_version: 0,
        name: None,
    };
    assert!(!auth
        .write_cookie_if_epoch(inflight_epoch, b"stale cookies")
        .unwrap());
    assert!(!auth.commit_session_if_epoch(
        inflight_epoch,
        Session {
            signed_in: true,
            plan: Plan::Premium,
            name: "Resurrected".into(),
            ..Session::default()
        },
        Some(&stale_saved),
    ));
    assert!(!auth.update_session_if_epoch(inflight_epoch, |s| {
        s.signed_in = true;
        s.name = "Resurrected".into();
    }));
    assert!(auth.info_if_epoch(inflight_epoch).is_none());
    assert!(!auth.session().signed_in);
    assert!(!auth.cookie_file.exists());
    assert!(!auth.identity_file.exists());
    let _ = fs::remove_dir_all(&dir);
}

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
    let dir =
        std::env::temp_dir().join(format!("seaow-auth-mobile-fail-{}", std::process::id()));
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
    let dir =
        std::env::temp_dir().join(format!("seaow-auth-mobile-brand-{}", std::process::id()));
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
    let dir =
        std::env::temp_dir().join(format!("seaow-auth-mobile-grace-{}", std::process::id()));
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
