//! Comprehensive unit and async tests for `seaowcore::auth` covering `SAPISIDHASH` determinism,
//! cookie injection rejection, v1.0.x `SavedIdentity` migration, HKDF-SHA256 `.seao` vault key
//! parity, Google Account `Prénom Nom` resolution, offline grace, and sign-out zeroing/callbacks.

use std::fs;
use std::sync::{Arc, Mutex};

use hkdf::Hkdf;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use url::Url;

use crate::sync::account_guard::{
    derive_offline_vault_key_for_account_id, derive_offline_vault_key_v1, parse_persisted_identity,
    AccountTransitionKind, PersistedAccountIdentity, SubscriptionPlan,
};

use super::*;

fn sample_menu(name: &str, handle: Option<&str>, channel_id: &str, premium: bool) -> Value {
    let mut header = json!({
        "accountName": { "runs": [{ "text": name }] },
        "accountPhoto": {
            "thumbnails": [
                { "url": "https://lh3.googleusercontent.com/avatar=s48" },
                { "url": "https://lh3.googleusercontent.com/avatar=s108" }
            ]
        },
        "channelId": channel_id
    });
    if let Some(h) = handle {
        header["channelHandle"] = json!({ "simpleText": h });
    }
    let link = if premium {
        "https://www.youtube.com/paid_memberships"
    } else {
        "https://music.youtube.com/musicpremium"
    };
    json!({
        "actions": [{
            "openPopupAction": {
                "popup": {
                    "multiPageMenuRenderer": {
                        "header": { "activeAccountHeaderRenderer": header },
                        "sections": [{
                            "multiPageMenuSectionRenderer": {
                                "items": [{
                                    "compactLinkRenderer": {
                                        "navigationEndpoint": {
                                            "urlEndpoint": { "url": link }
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

fn sample_accounts_list(full_name: &str, email: &str) -> Value {
    json!({
        "contents": [
            {
                "accountItemSectionRenderer": {
                    "header": {
                        "accountItemSectionHeaderRenderer": {
                            "googleAccountHeaderRenderer": {
                                "name": { "simpleText": "Unselected User" }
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
                                "name": { "simpleText": full_name },
                                "email": { "simpleText": email }
                            }
                        }
                    },
                    "contents": [{ "accountItem": { "isSelected": true } }]
                }
            }
        ]
    })
}

#[test]
fn sapisidhash_is_deterministic_sha1_of_timestamp_cookie_and_origin() {
    let expected_hex: String = Sha1::digest(b"1700000000 my_sapisid_val https://music.youtube.com")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        sapisid_sha1_hex(1_700_000_000, "my_sapisid_val", YOUTUBE_MUSIC_ORIGIN),
        expected_hex
    );
    assert_eq!(
        build_sapisidhash_header(1_700_000_000, "my_sapisid_val", YOUTUBE_MUSIC_ORIGIN),
        format!("SAPISIDHASH 1700000000_{expected_hex}")
    );

    // Known fixed vector check for ts=1, sapisid="abc", origin="https://music.youtube.com"
    let expected_small: String = Sha1::digest(b"1 abc https://music.youtube.com")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        build_sapisidhash_header(1, "abc", YOUTUBE_MUSIC_ORIGIN),
        format!("SAPISIDHASH 1_{expected_small}")
    );
}

#[test]
fn cookie_validation_rejects_crlf_nul_tabs_empty_and_oversized_headers() {
    assert!(is_valid_cookie_header("SID=abc; SAPISID=xyz/123"));
    assert_eq!(
        validate_cookie_header("  SID=abc; SAPISID=xyz  ").unwrap(),
        "SID=abc; SAPISID=xyz"
    );

    for bad in [
        "",
        "   ",
        "SAPISID=ok\r\nX-Injected: 1",
        "SAPISID=ok\nAuthorization: evil",
        "SAPISID=ok\0tail",
        "SAPISID=ok\tvalue",
        "\r\nSAPISID=ok",
    ] {
        assert!(!is_valid_cookie_header(bad), "expected rejection for {bad:?}");
        assert!(validate_cookie_header(bad).is_err());
    }
    let oversized = "a".repeat(MAX_COOKIE_HEADER_BYTES + 1);
    assert!(!is_valid_cookie_header(&oversized));
    assert!(validate_cookie_header(&oversized).is_err());
}

#[test]
fn cookie_parser_extracts_sapisid_and_secure_papisid_fallbacks_in_priority_order() {
    assert_eq!(
        extract_sapisid("SID=1; __Secure-1PAPISID=p1; __Secure-3PAPISID=p3; SAPISID=main"),
        Some("main".into())
    );
    assert_eq!(
        extract_sapisid("SID=1; __Secure-1PAPISID=p1; __Secure-3PAPISID=p3"),
        Some("p3".into())
    );
    assert_eq!(
        extract_sapisid("SID=1; __Secure-1PAPISID=p1; APISID=ap"),
        Some("p1".into())
    );
    assert_eq!(extract_sapisid("SID=1; APISID=ap"), Some("ap".into()));
    assert_eq!(extract_sapisid("SID=1; HSID=2"), None);
    assert_eq!(extract_sapisid("SAPISID=bad\r\nheader"), None);

    let all = parse_sapisid_cookies(
        "SAPISID=s0; __Secure-1PAPISID=s1; __Secure-3PAPISID=s3; APISID=sa",
    );
    assert_eq!(all.sapisid.as_deref(), Some("s0"));
    assert_eq!(all.secure_1papisid.as_deref(), Some("s1"));
    assert_eq!(all.secure_3papisid.as_deref(), Some("s3"));
    assert_eq!(all.apisid.as_deref(), Some("sa"));
    assert_eq!(all.primary(), Some("s0"));
}

#[test]
fn trusted_auth_navigation_and_authuser_extraction_match_v1_security_rules() {
    assert!(is_trusted_auth_navigation(&Url::parse("about:blank").unwrap()));
    assert!(is_trusted_auth_navigation(&Url::parse(GOOGLE_LOGIN_URL).unwrap()));
    assert!(is_trusted_auth_navigation(
        &Url::parse("https://accounts.google.fr/v3/signin").unwrap()
    ));
    assert!(is_trusted_auth_navigation(
        &Url::parse("https://consent.google.co.uk/m").unwrap()
    ));
    for bad in [
        "http://accounts.google.com/",
        "https://accounts.google.com:8443/",
        "https://user:pass@accounts.google.com/",
        "https://evilgoogle.com/",
        "https://google.com.evil.com/",
    ] {
        assert!(!is_trusted_auth_navigation(&Url::parse(bad).unwrap()), "{bad}");
    }

    let chooser = Url::parse("https://accounts.google.com/u/2/AccountChooser?pageId=brand42").unwrap();
    assert_eq!(
        extract_authuser_from_url(&chooser),
        (Some("2".into()), Some("brand42".into()))
    );
    let spoof = Url::parse("https://evilgoogle.com/?authuser=9&pageId=spoof").unwrap();
    assert_eq!(extract_authuser_from_url(&spoof), (None, None));
}

#[test]
fn google_account_full_name_extracts_prenom_nom_and_rejects_handles_and_emails() {
    let payload = sample_accounts_list("  Aurélien Closson  ", "aurelien@example.com");
    assert_eq!(
        google_account_full_name(&payload).as_deref(),
        Some("Aurélien Closson")
    );
    for invalid in [
        json!({ "googleAccountHeaderRenderer": { "name": { "simpleText": "@riyu" } } }),
        json!({ "googleAccountHeaderRenderer": { "name": { "simpleText": "user@example.com" } } }),
        json!({ "googleAccountHeaderRenderer": { "name": { "simpleText": "   " } } }),
    ] {
        assert_eq!(google_account_full_name(&invalid), None);
    }
}

#[test]
fn legacy_v1_identity_parsing_respects_desktop_and_android_scope_rules() {
    let raw = r#"{"authuser":"1","page_id":"brand-7","cookie_header":"SID=s; SAPISID=sap","sapisid":"sap","cookie_scope_version":0,"name":"Aurélien Closson"}"#;
    let desktop = parse_persisted_identity(raw, false).expect("desktop v1.0.x must restore");
    assert_eq!(desktop.authuser, "1");
    assert_eq!(desktop.page_id.as_deref(), Some("brand-7"));
    assert_eq!(desktop.display_name, "Aurélien Closson");
    assert!(parse_persisted_identity(raw, true).is_none());
}

#[test]
fn hkdf_v1_salt_parity_and_account_id_fallback_match_specification() {
    let master = [0xABu8; 32];
    let k_default = derive_offline_vault_key_v1(&master, "0", None).unwrap();
    let hk = Hkdf::<Sha256>::new(Some(b"SEAOW-OFFLINE-ACCOUNT-V2:0:default"), &master);
    let mut expected = [0u8; 32];
    hk.expand(b"seaow-music-offline-account-key-v2", &mut expected).unwrap();
    assert_eq!(k_default, expected);

    let k_brand = derive_offline_vault_key_v1(&master, "0", Some("brand-9")).unwrap();
    assert_ne!(k_default, k_brand);

    let k_acct = derive_offline_vault_key_for_account_id(&master, "UCabcdefghijklmnopqrstuv").unwrap();
    assert_ne!(k_default, k_acct);
    assert!(derive_offline_vault_key_for_account_id(&master, "   ").is_none());
}

#[tokio::test]
async fn auth_store_verifies_live_payloads_upgrades_v1_disk_and_dispatches_sign_out_purge() {
    let dir = std::env::temp_dir().join(format!("seaow_auth_store_full_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // Seed a real v1.0.x master.key and snake_case identity.json (SavedIdentity)
    let master_key = [0x77u8; 32];
    fs::write(dir.join("master.key"), master_key).unwrap();
    fs::write(
        dir.join("identity.json"),
        json!({
            "authuser": "0",
            "page_id": "brand-riyu",
            "cookie_header": "SID=old_sid; SAPISID=sap_riyu",
            "sapisid": "sap_riyu",
            "cookie_scope_version": 0,
            "name": "Riyu"
        })
        .to_string(),
    )
    .unwrap();

    let store = AuthStore::open(&dir).unwrap();
    let events: Arc<Mutex<Vec<AuthSessionEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let events_ref = Arc::clone(&events);
    store.on_session_event(Arc::new(move |ev| {
        events_ref.lock().unwrap().push(ev);
    }));

    // 1. Migrated v1.0.x session is immediately signed in with exact v1.0.x vault key!
    assert!(store.is_signed_in());
    assert_eq!(store.authuser(), "0");
    assert_eq!(store.page_id().as_deref(), Some("brand-riyu"));
    let v1_key = store.derive_offline_vault_key().unwrap();
    assert_eq!(
        v1_key,
        derive_offline_vault_key_v1(&master_key, "0", Some("brand-riyu")).unwrap()
    );
    let headers = store.request_headers().expect("migrated session must sign headers");
    assert!(headers.authorization.starts_with("SAPISIDHASH "));
    assert_eq!(headers.authuser, "0");
    assert_eq!(headers.page_id.as_deref(), Some("brand-riyu"));

    // 2. Refresh resolves Google Account full name (`Aurélien Closson`) + handle (`@riyu`),
    //    upgrades `identity.json` to camelCase WITHOUT purging `.seao` downloads!
    let refreshed = store
        .refresh_session_with(
            |_| async {
                Ok(sample_menu(
                    "Riyu",
                    Some("@riyu"),
                    "UCrrrrrrrrrrrrrrrrrrrrrr",
                    true,
                ))
            },
            |_| async { Ok(sample_accounts_list("Aurélien Closson", "aurelien@example.com")) },
        )
        .await
        .unwrap();
    assert!(refreshed.signed_in);
    assert_eq!(refreshed.full_name, "Aurélien Closson");
    assert_eq!(refreshed.handle.as_deref(), Some("@riyu"));
    assert_eq!(refreshed.plan, SubscriptionPlan::Premium);
    assert_eq!(store.derive_offline_vault_key().unwrap(), v1_key);
    assert!(store.check_playback().is_ok());

    let upgraded_disk: PersistedAccountIdentity =
        serde_json::from_str(&fs::read_to_string(dir.join("identity.json")).unwrap()).unwrap();
    assert_eq!(upgraded_disk.account_id, "UCrrrrrrrrrrrrrrrrrrrrrr");
    assert_eq!(upgraded_disk.display_name, "Aurélien Closson");

    // 3. Offline transient network error during refresh keeps session intact (offline grace)
    let offline_snap = store
        .refresh_session_with(
            |_| async { Err("network: timeout".into()) },
            |_| async { Err("network: timeout".into()) },
        )
        .await
        .unwrap();
    assert!(offline_snap.signed_in);
    assert_eq!(offline_snap.full_name, "Aurélien Closson");

    // 4. Sign-out scrubs credentials, deletes identity.json, purges .seao files, and fires event
    let offline_dir = dir.join("offline");
    fs::create_dir_all(&offline_dir).unwrap();
    fs::write(offline_dir.join("song.seao"), b"ciphertext").unwrap();

    let (out, purged) = store.sign_out_and_purge(&offline_dir).unwrap();
    assert_eq!(purged, 1);
    assert!(out.purge_offline_vault);
    assert!(!store.is_signed_in());
    assert!(store.request_headers().is_none());
    assert!(store.derive_offline_vault_key().is_none());
    assert_eq!(store.check_playback(), Err(AuthError::SignInRequired));
    assert!(!dir.join("identity.json").exists());

    let recorded = events.lock().unwrap();
    assert!(matches!(recorded.first(), Some(AuthSessionEvent::Refreshed { .. })));
    assert!(matches!(recorded.last(), Some(AuthSessionEvent::SignedOut { purge_offline_vault: true, .. })));

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn auth_store_rejects_401_on_refresh_and_enforces_free_tier_playback_gate() {
    let store = AuthStore::in_memory();
    let res = store
        .verify_and_commit_cookies_with(
            "SID=s; __Secure-3PAPISID=sec3p".into(),
            Some("0".into()),
            None,
            1,
            |hdrs| async move {
                assert!(hdrs.authorization.starts_with("SAPISIDHASH "));
                Ok(sample_menu("Free User", None, "UCffffffffffffffffffffff", false))
            },
            |_| async { Ok(json!({ "actions": [] })) },
        )
        .await
        .unwrap();
    assert_eq!(res.outcome.transition, AccountTransitionKind::InitialSignIn);
    assert_eq!(res.snapshot.plan, SubscriptionPlan::Free);
    assert_eq!(store.check_playback(), Err(AuthError::PremiumRequired));
    assert!(store.derive_offline_vault_key().is_none());

    // Explicit 401 ("auth_required") on refresh must sign out instead of granting offline grace.
    let err = store
        .refresh_session_with(
            |_| async { Err("auth_required".into()) },
            |_| async { Err("auth_required".into()) },
        )
        .await
        .unwrap_err();
    assert_eq!(err, AuthError::AuthRejected);
    assert!(!store.is_signed_in());
}
