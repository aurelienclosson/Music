//! Unit tests for authentication state, HKDF offline keys, SAPISIDHASH,
//! Google Account `Prénom Nom` parsing, auth navigation allowlists, and epoch guards.

use std::fs;
use std::sync::atomic::Ordering;

use serde_json::json;
use sha1::{Digest, Sha1};
use tauri::Url;

use super::account::*;
use super::cookies::*;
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
    assert_ne!(
        k1, k2,
        "different installations must derive independent 256-bit keys"
    );

    auth1.set_identity("1".into(), None);
    let k1_other_user = auth1.offline_key().unwrap();
    assert_ne!(
        k1, k1_other_user,
        "different accounts must derive distinct keys"
    );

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
fn google_account_full_name_extracts_prenom_nom_and_rejects_handles_or_emails() {
    let simple_payload = json!({
        "actions": [{
            "getMultiPageMenuAction": {
                "menu": {
                    "multiPageMenuRenderer": {
                        "sections": [{
                            "accountSectionListRenderer": {
                                "header": {
                                    "googleAccountHeaderRenderer": {
                                        "name": { "simpleText": "  Aurélien Closson  " },
                                        "email": { "simpleText": "aurelien@example.com" }
                                    }
                                },
                                "contents": [{
                                    "accountItemSectionRenderer": {
                                        "contents": [{
                                            "accountItem": {
                                                "accountName": { "simpleText": "Riyu" },
                                                "isSelected": true
                                            }
                                        }]
                                    }
                                }]
                            }
                        }]
                    }
                }
            }
        }]
    });
    assert_eq!(
        google_account_full_name(&simple_payload).as_deref(),
        Some("Aurélien Closson")
    );

    let section_header_runs = json!({
        "contents": [
            {
                "accountItemSectionRenderer": {
                    "header": {
                        "accountItemSectionHeaderRenderer": {
                            "googleAccountHeaderRenderer": {
                                "name": { "simpleText": "Other Person" }
                            }
                        }
                    },
                    "contents": [{ "accountItem": { "isSelected": false } }]
                }
            },
            {
                "accountItemSectionRenderer": {
                    "header": {
                        "accountItemSectionHeaderRenderer": {
                            "googleAccountHeaderRenderer": {
                                "name": { "runs": [{ "text": "Aurélien" }, { "text": " " }, { "text": "Closson" }] }
                            }
                        }
                    },
                    "contents": [{ "accountItem": { "isSelected": true } }]
                }
            }
        ]
    });
    assert_eq!(
        google_account_full_name(&section_header_runs).as_deref(),
        Some("Aurélien Closson")
    );

    for invalid in [
        json!({ "googleAccountHeaderRenderer": { "name": { "simpleText": "@riyu" } } }),
        json!({ "googleAccountHeaderRenderer": { "name": { "simpleText": "aurelien@example.com" } } }),
        json!({ "googleAccountHeaderRenderer": { "name": { "simpleText": "   " } } }),
        json!({ "actions": [] }),
    ] {
        assert_eq!(google_account_full_name(&invalid), None);
    }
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
    assert!(!auth.update_and_save_session_if_epoch(inflight_epoch, |s| {
        s.signed_in = true;
        s.name = "Resurrected".into();
    }));
    assert!(auth.info_if_epoch(inflight_epoch).is_none());
    assert!(!auth.session().signed_in);
    assert!(!auth.cookie_file.exists());
    assert!(!auth.identity_file.exists());
    let _ = fs::remove_dir_all(&dir);
}
