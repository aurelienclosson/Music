//! Unit tests for direct InnerTube stream extraction, challenge solver sandboxing,
//! format selection, playback tracking URL allowlists, and client failover policies.

use std::path::Path;
use std::process::Command;

use reqwest::{header, Client};
use serde_json::json;

use crate::audio::Quality;

use super::formats::{
    best_audio, best_video, best_video_with_ceiling, build_mobile_player_request,
    choose_client_order, format_playability_error, needs_session_reload, number_after,
    parse_config, parse_iframe_api_player_path, percent_decode, percent_encode, playability_issue,
    playback_ping_url, player_id, query_value, random_cpn, read_format, with_params, StreamClient,
    MOBILE_CLIENT_VERSION, MOBILE_PLAYER_API, MOBILE_USER_AGENT,
};
use super::solver::{
    build_deno_command, deno_cache_dir_for_script, load_with_priority, solve_with_priority,
    solver_script, web_solver_bundle,
};
use super::Native;

#[test]
fn the_page_gives_version_visitor_and_player_script() {
    let page = r#"x"VISITOR_DATA":"Cgt%3D%3D","INNERTUBE_CONTEXT_CLIENT_VERSION":"1.20261006.10.00",y <script src="/s/player/5203c085/player_es6.vflset/en_US/base.js" nonce="a">"#;
    let c = parse_config(page).unwrap();
    assert_eq!(c.client_version, "1.20261006.10.00");
    assert_eq!(c.visitor_data, "Cgt%3D%3D");
    assert_eq!(c.player_path, "/s/player/5203c085/player_es6.vflset/en_US/base.js");
    assert_eq!(player_id(&c.player_path), Some("5203c085"));
    assert!(parse_config("nothing here").is_none());
}

#[test]
fn the_signature_timestamp_is_found_after_its_name() {
    assert_eq!(number_after("a,signatureTimestamp:20732,b", "signatureTimestamp"), Some(20732));
    assert_eq!(number_after("signatureTimestamp = 1,sts:20732;", "signatureTimestamp"), None, "too short to be one");
    assert_eq!(number_after("x sts=20733", "sts"), Some(20733));
}

#[test]
fn a_ciphered_format_is_taken_apart() {
    let f = json!({"signatureCipher": "s=AB%3DCD&sp=sig&url=https%3A%2F%2Frr1.googlevideo.com%2Fvideoplayback%3Fexpire%3D4102444800%26n%3Dxyz%26c%3DWEB_REMIX"});
    let read = read_format(&f).unwrap();
    assert_eq!(read.signature.as_deref(), Some("AB=CD"));
    assert_eq!(read.parameter, "sig");
    assert_eq!(read.url, "https://rr1.googlevideo.com/videoplayback?expire=4102444800&n=xyz&c=WEB_REMIX");
    assert_eq!(query_value(&read.url, "n").as_deref(), Some("xyz"));
    let plain = read_format(&json!({"url": "https://a/b?c=1"})).unwrap();
    assert_eq!((plain.signature, plain.url.as_str()), (None, "https://a/b?c=1"));
    assert!(read_format(&json!({})).is_none());
}

#[test]
fn solved_values_replace_or_join_the_other_parameters_untouched() {
    let url = with_params("https://a/v?expire=1&n=old&x=a%2Bb", &[("n", "new value"), ("sig", "A=B/C")]);
    assert_eq!(url, "https://a/v?expire=1&n=new%20value&x=a%2Bb&sig=A%3DB%2FC");
    assert_eq!(with_params("https://a/v", &[("k", "1")]), "https://a/v?k=1");
}

#[test]
fn playback_tracking_accepts_only_the_youtube_https_host_family() {
    for raw in [
        "https://youtube.com/api/stats/playback",
        "https://s.youtube.com/api/stats/playback",
        "https://www.youtube.com/api/stats/playback",
        "https://music.youtube.com/api/stats/playback",
        "https://a.b.youtube.com/api/stats/playback",
        "HTTPS://MUSIC.YOUTUBE.COM:443/api/stats/playback",
    ] {
        assert!(playback_ping_url(raw).is_some(), "legitimate destination refused: {raw}");
    }
}

#[test]
fn playback_tracking_refuses_external_ambiguous_or_nonstandard_destinations() {
    for raw in [
        "http://s.youtube.com/api/stats/playback",
        "https://s.youtube.com:80/api/stats/playback",
        "https://s.youtube.com:8443/api/stats/playback",
        "https://youtube.com.evil.example/api/stats/playback",
        "https://notyoutube.com/api/stats/playback",
        "https://youtube-com.example/api/stats/playback",
        "https://www.google.com/api/stats/playback",
        "https://youtu.be/api/stats/playback",
        "https://127.0.0.1/api/stats/playback",
        "https://[::1]/api/stats/playback",
        "https://youtube.com@evil.example/api/stats/playback",
        "https://user:secret@s.youtube.com/api/stats/playback",
        "https://user@s.youtube.com/api/stats/playback",
        "https://@s.youtube.com/api/stats/playback",
        "https://:@s.youtube.com/api/stats/playback",
        "https://.youtube.com/api/stats/playback",
        "https://a..youtube.com/api/stats/playback",
        "https://-a.youtube.com/api/stats/playback",
        "https://youtube.com./api/stats/playback",
        "//s.youtube.com/api/stats/playback",
        "https:s.youtube.com/api/stats/playback",
        " https://s.youtube.com/api/stats/playback",
        "https://s.you\ntube.com/api/stats/playback",
        "javascript:alert(1)",
        "invalid",
    ] {
        assert!(playback_ping_url(raw).is_none(), "unsafe destination accepted: {raw}");
    }
}

#[test]
fn playback_tracking_preserves_signed_queries_and_the_playback_nonce() {
    let raw = "https://s.youtube.com/api/stats/playback?ei=signed%2Bvalue%3D&x=a%2fb&x=second&cpn=old&next=https%3A%2F%2Foutside.example";
    let updated = with_params(raw, &[("ver", "2"), ("cpn", "new-cpn_123-4567")]);
    let checked = playback_ping_url(&updated).unwrap();
    assert_eq!(checked.as_str(), updated);
    assert_eq!(checked.query(), Some("ei=signed%2Bvalue%3D&x=a%2fb&x=second&cpn=new-cpn_123-4567&next=https%3A%2F%2Foutside.example&ver=2"));
    assert_eq!(query_value(checked.as_str(), "cpn").as_deref(), Some("new-cpn_123-4567"));
}

#[test]
fn lower_qualities_stay_under_their_ceiling() {
    let response = json!({"streamingData": {"adaptiveFormats": [
        {"mimeType": "audio/mp4", "bitrate": 48_000, "itag": 139},
        {"mimeType": "audio/webm", "bitrate": 70_000, "itag": 250},
        {"mimeType": "audio/webm", "bitrate": 136_000, "itag": 251},
        {"mimeType": "audio/webm", "bitrate": 270_000, "itag": 774},
    ]}});
    assert_eq!(best_audio(&response, Quality::Low).unwrap()["itag"], 250);
    assert_eq!(best_audio(&response, Quality::Normal).unwrap()["itag"], 251);
    assert_eq!(best_audio(&response, Quality::High).unwrap()["itag"], 774);
    let heavy = json!({"streamingData": {"adaptiveFormats": [{"mimeType": "audio/webm", "bitrate": 270_000, "itag": 774}]}});
    assert_eq!(best_audio(&heavy, Quality::Low).unwrap()["itag"], 774, "the lightest there is when none fits");
}

#[test]
fn the_best_audio_format_is_the_one_with_the_highest_bitrate() {
    let response = json!({"streamingData": {"adaptiveFormats": [
        {"mimeType": "video/mp4", "bitrate": 9_000_000, "itag": 1},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 136_000, "itag": 251},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 270_000, "itag": 774},
    ]}});
    assert_eq!(best_audio(&response, Quality::High).unwrap()["itag"], 774);
    assert!(best_audio(&json!({}), Quality::High).is_none());
}

#[test]
fn the_picture_is_the_tallest_that_fits_in_h264_and_muxed_formats_are_the_last_resort() {
    let response = json!({"streamingData": {
        "adaptiveFormats": [
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 130_000, "itag": 140},
            {"mimeType": "video/mp4; codecs=\"av01.0.08M.08\"", "height": 1080, "bitrate": 4_000_000, "itag": 399},
            {"mimeType": "video/mp4; codecs=\"avc1.640028\"", "height": 1080, "bitrate": 2_000_000, "itag": 137},
            {"mimeType": "video/webm; codecs=\"vp9\"", "height": 1080, "bitrate": 1_500_000, "itag": 248},
            {"mimeType": "video/mp4; codecs=\"avc1.640028\"", "height": 720, "bitrate": 1_000_000, "itag": 136},
            {"mimeType": "video/mp4; codecs=\"av01\"", "height": 2160, "bitrate": 9_000_000, "itag": 701}],
        "formats": [{"mimeType": "video/mp4", "height": 360, "itag": 18}]}});
    let (best, muxed) = best_video(&response).unwrap();
    assert_eq!((best["itag"].as_u64(), muxed), (Some(137), false));
    let (best_720, muxed_720) = best_video_with_ceiling(&response, Some(720)).unwrap();
    assert_eq!((best_720["itag"].as_u64(), muxed_720), (Some(136), false));
    let only_muxed = json!({"streamingData": {"adaptiveFormats": [{"mimeType": "audio/mp4", "bitrate": 1}], "formats": [{"mimeType": "video/mp4", "height": 360, "itag": 18}, {"mimeType": "video/mp4", "height": 240, "itag": 17}]}});
    let (best, muxed) = best_video(&only_muxed).unwrap();
    assert_eq!((best["itag"].as_u64(), muxed), (Some(18), true));
    assert!(best_video(&json!({"streamingData": {}})).is_none());
}

#[test]
fn percent_coding_round_trips() {
    assert_eq!(percent_decode("a%20b+c%3D"), "a b c=");
    assert_eq!(percent_decode("100%"), "100%");
    assert_eq!(percent_decode(&percent_encode("é=/ +")), "é=/ +");
}

#[test]
fn playback_nonces_are_sixteen_url_safe_characters_and_differ() {
    let (a, b) = (random_cpn(), random_cpn());
    assert_eq!(a.len(), 16);
    assert!(a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'));
    assert_ne!(a, b);
}

#[test]
fn best_audio_excludes_drm_and_unsupported_surround_codecs() {
    let response = json!({"streamingData": {"adaptiveFormats": [
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 270_000, "drmFamilies": ["WIDEVINE"], "itag": 774},
        {"mimeType": "audio/mp4; codecs=\"ec-3\"", "bitrate": 384_000, "audioChannels": 6, "itag": 328},
        {"mimeType": "audio/mp4; codecs=\"ac-3\"", "bitrate": 384_000, "audioChannels": 6, "itag": 327},
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 136_000, "audioChannels": 2, "itag": 251},
        {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 256_000, "audioChannels": 2, "itag": 141},
    ]}});
    assert_eq!(best_audio(&response, Quality::High).unwrap()["itag"], 141);
    assert_eq!(best_audio(&response, Quality::Normal).unwrap()["itag"], 251);

    let drm_only = json!({"streamingData": {"adaptiveFormats": [
        {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 270_000, "drmFamilies": ["WIDEVINE"], "itag": 774},
    ]}});
    assert!(best_audio(&drm_only, Quality::High).is_none());
}

#[test]
fn iframe_api_player_path_is_extracted_cleanly() {
    let script = r#"var x = "https:\/\/www.youtube.com\/s\/player\/b6fad11a\/www-widgetapi.vflset\/www-widgetapi.js";"#;
    assert_eq!(
        parse_iframe_api_player_path(&script.replace("\\/", "/")).as_deref(),
        Some("/s/player/b6fad11a/player_ias.vflset/en_US/base.js")
    );
    assert!(parse_iframe_api_player_path("no player here").is_none());
}

#[test]
fn the_solver_script_holds_the_bundles_and_the_worker() {
    let script = solver_script();
    assert!(script.contains("var lib=") && script.contains("var jsc=") && script.contains("op === \"solve\""));
}

#[test]
fn web_solver_bundle_sandboxes_global_location_for_webview() {
    let bundle = web_solver_bundle();
    assert!(bundle.contains("var lib=") && bundle.contains("var jsc="));
    assert!(!bundle.contains("globalThis.location ="));
    assert!(bundle.contains("var __yt_real = Function(\"return this\")()"));
    assert!(bundle.contains("t.functions=n") || bundle.contains("o.functions=t"));
    assert!(bundle.contains("typeof jsc.default === \"function\""));

    let deno_bin = if cfg!(windows) { "deno.exe" } else { "deno" };
    let deno_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("playback").join(deno_bin);
    let has_real_deno = std::fs::metadata(&deno_path).is_ok_and(|m| m.is_file() && m.len() > 0);
    let has_node = !has_real_deno
        && Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
    if has_real_deno || has_node {
        let test_js = format!(
            "{bundle}\n{}",
            r#"
            Object.defineProperty(globalThis, "location", {
                configurable: true,
                get() { return { hostname: "tauri.localhost" }; },
                set() { throw new Error("FATAL: real globalThis.location was mutated!"); }
            });
            const samplePlayer = 'var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){if(window.location.hostname==="www.youtube.com"){this.m.s=this.m.s?this.m.s.split("").reverse().join(""):null;this.m.n=this.m.n?"ok_"+this.m.n:null}};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);';
            const out = jsc({ type: "player", player: samplePlayer, requests: [], output_preprocessed: true });
            if (!out || !out.preprocessed_player) throw new Error("missing preprocessed_player");
            const fns = { n: null, sig: null };
            new Function("_result", out.preprocessed_player)(fns);
            if (typeof fns.sig !== "function" || typeof fns.n !== "function") throw new Error("failed to extract solver functions");
            if (fns.sig("abcd") !== "dcba") throw new Error("unexpected sig result: " + fns.sig("abcd"));
            if (fns.n("123") !== "ok_123") throw new Error("unexpected n result: " + fns.n("123"));
            if (globalThis.location.hostname !== "tauri.localhost") throw new Error("real location changed");
            "#
        );
        let tmp = std::env::temp_dir().join("seaow-web-solver-test.js");
        let tmp_deno_dir = std::env::temp_dir().join("seaow-web-solver-deno-cache");
        std::fs::write(&tmp, test_js).expect("write test js");
        let status = if has_real_deno {
            Command::new(&deno_path)
                .env("DENO_DIR", &tmp_deno_dir)
                .env("NO_UPDATE_CHECK", "1")
                .env("DENO_NO_UPDATE_CHECK", "1")
                .args(["run", "--quiet", "--no-prompt", "--no-lock", "--no-config", "--no-remote", "--no-npm"])
                .arg(&tmp)
                .status()
                .expect("run deno")
        } else {
            Command::new("node")
                .arg(&tmp)
                .status()
                .expect("run node")
        };
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_dir_all(&tmp_deno_dir);
        assert!(status.success(), "web_solver_bundle execution in JS runtime failed");
    }
}

#[test]
fn client_order_prioritizes_web_remix_when_js_runtime_exists_and_flips_on_playback_failure() {
    assert_eq!(choose_client_order(true, None), [StreamClient::WebRemix, StreamClient::AndroidVr]);
    assert_eq!(choose_client_order(false, None), [StreamClient::AndroidVr, StreamClient::WebRemix]);
    assert_eq!(StreamClient::WebRemix.log_name(), "WEB_REMIX");
    assert_eq!(StreamClient::AndroidVr.log_name(), "ANDROID_VR");

    let native = Native::new(crate::auth::Auth::new(std::env::temp_dir()), std::env::temp_dir());
    native.record_client_used("trackA", StreamClient::WebRemix);
    native.note_playback_failure("trackA");
    let state_a = native.client_prefs.lock().unwrap().get("trackA").copied();
    assert_eq!(choose_client_order(true, state_a), [StreamClient::AndroidVr, StreamClient::WebRemix]);

    native.record_client_used("trackB", StreamClient::AndroidVr);
    native.note_playback_failure("trackB");
    let state_b = native.client_prefs.lock().unwrap().get("trackB").copied();
    assert_eq!(choose_client_order(false, state_b), [StreamClient::WebRemix, StreamClient::AndroidVr]);

    native.reset();
    assert!(native.client_prefs.lock().unwrap().is_empty());
}

#[test]
fn mobile_player_request_targets_youtube_without_web_cookies_or_auth() {
    let client = Client::new();
    let req = build_mobile_player_request(&client, "dQw4w9WgXcQ").build().expect("valid request");
    assert_eq!(req.url().as_str(), MOBILE_PLAYER_API);
    assert_eq!(req.url().host_str(), Some("www.youtube.com"));

    let headers = req.headers();
    assert_eq!(headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()), Some(MOBILE_USER_AGENT));
    assert_eq!(headers.get("X-YouTube-Client-Name").and_then(|v| v.to_str().ok()), Some("28"));
    assert_eq!(headers.get("X-YouTube-Client-Version").and_then(|v| v.to_str().ok()), Some(MOBILE_CLIENT_VERSION));
    for forbidden in [
        header::COOKIE.as_str(),
        header::AUTHORIZATION.as_str(),
        header::ORIGIN.as_str(),
        "x-origin",
        "x-goog-authuser",
        "x-goog-pageid",
    ] {
        assert!(headers.get(forbidden).is_none(), "ANDROID_VR request must omit {forbidden}");
    }
}

#[test]
fn playability_issue_extracts_status_sanitized_reason_and_reload_signal() {
    assert!(playability_issue(&json!({"playabilityStatus": {"status": "OK"}})).is_none());

    let reload_payload = json!({
        "playabilityStatus": {
            "status": "UNPLAYABLE",
            "reason": "The page needs\nto be   reloaded."
        }
    });
    let (status, reason) = playability_issue(&reload_payload).unwrap();
    assert_eq!(status, "UNPLAYABLE");
    assert_eq!(reason.as_deref(), Some("The page needs to be reloaded."));
    assert!(needs_session_reload(status, reason.as_deref()));
    assert_eq!(
        format_playability_error("track", status, reason.as_deref()),
        "track not playable (UNPLAYABLE: The page needs to be reloaded.)"
    );

    let nested_payload = json!({
        "playabilityStatus": {
            "status": "UNPLAYABLE",
            "errorScreen": {
                "playerErrorMessageRenderer": {
                    "reason": {"simpleText": "Video unavailable"}
                }
            }
        }
    });
    let (status, reason) = playability_issue(&nested_payload).unwrap();
    assert_eq!(status, "UNPLAYABLE");
    assert_eq!(reason.as_deref(), Some("Video unavailable"));
    assert!(!needs_session_reload(status, reason.as_deref()));
}

#[test]
fn deno_worker_confines_deno_dir_inside_seaow_native_and_disables_update_checks() {
    use std::ffi::{OsStr, OsString};
    use crate::paths::{
        resolve_linux_data_dir, resolve_windows_local_dir, APP_DIR_CANARY, APP_DIR_PTB,
        APP_DIR_RELEASE,
    };

    let win_base = OsString::from(r"C:\Users\Alex\AppData\Local");
    let linux_home = OsString::from("/home/alex");

    for channel in [APP_DIR_RELEASE, APP_DIR_PTB, APP_DIR_CANARY] {
        let win_native = resolve_windows_local_dir(Some(&win_base), channel)
            .unwrap()
            .join("native");
        let win_script = win_native.join("solver.js");
        let win_cache = deno_cache_dir_for_script(&win_script);
        assert_eq!(win_cache, win_native.join("deno_cache"));
        assert!(win_cache.starts_with(&win_native));

        let linux_native = resolve_linux_data_dir(None, Some(&linux_home), channel)
            .unwrap()
            .join("native");
        let linux_script = linux_native.join("solver.js");
        let linux_cache = deno_cache_dir_for_script(&linux_script);
        assert_eq!(linux_cache, linux_native.join("deno_cache"));
        assert!(linux_cache.starts_with(&linux_native));

        let cmd = build_deno_command(Path::new("deno"), &linux_script);
        let envs: std::collections::HashMap<_, _> = cmd.get_envs().collect();
        assert_eq!(
            envs.get(OsStr::new("DENO_DIR")).copied().flatten(),
            Some(linux_cache.as_os_str())
        );
        assert_eq!(
            envs.get(OsStr::new("NO_UPDATE_CHECK")).copied().flatten(),
            Some(OsStr::new("1"))
        );
        assert_eq!(
            envs.get(OsStr::new("DENO_NO_UPDATE_CHECK")).copied().flatten(),
            Some(OsStr::new("1"))
        );
    }
}

#[test]
fn solver_priority_uses_in_app_web_solver_first_without_spawning_deno() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    tauri::async_runtime::block_on(async {
        let sig = Some("raw_sig".to_owned());
        let n = Some("raw_n".to_owned());

        // 1. Desktop/Mobile runtime with AppHandle present: WebWorker runs first, Deno count == 0.
        let (web_loads, deno_loads) = (AtomicUsize::new(0), AtomicUsize::new(0));
        load_with_priority(
            true,
            true,
            || {
                web_loads.fetch_add(1, Ordering::SeqCst);
                async { Ok(()) }
            },
            || {
                deno_loads.fetch_add(1, Ordering::SeqCst);
                async { Ok(()) }
            },
        )
        .await
        .unwrap();
        assert_eq!((web_loads.load(Ordering::SeqCst), deno_loads.load(Ordering::SeqCst)), (1, 0));

        // 2. WebWorker returns "unknown player" once (e.g. worker restart): reloads in WebWorker with 0 Deno calls.
        let (web_solves, web_reloads, deno_solves) = (
            AtomicUsize::new(0),
            AtomicUsize::new(0),
            AtomicUsize::new(0),
        );
        let solved = solve_with_priority(
            true,
            true,
            &sig,
            &n,
            || {
                let attempt = web_solves.fetch_add(1, Ordering::SeqCst);
                async move {
                    if attempt == 0 {
                        Err("unknown player".into())
                    } else {
                        Ok(json!({"sig": {"raw_sig": "solved_sig"}, "n": {"raw_n": "solved_n"}}))
                    }
                }
            },
            || {
                web_reloads.fetch_add(1, Ordering::SeqCst);
                async { Ok(()) }
            },
            || {
                deno_solves.fetch_add(1, Ordering::SeqCst);
                async { Err("deno should not run".into()) }
            },
            || async { Err("deno load should not run".into()) },
        )
        .await
        .unwrap();
        assert_eq!(solved, (Some("solved_sig".into()), Some("solved_n".into())));
        assert_eq!(web_solves.load(Ordering::SeqCst), 2);
        assert_eq!(web_reloads.load(Ordering::SeqCst), 1);
        assert_eq!(deno_solves.load(Ordering::SeqCst), 0);

        // 3. WebWorker fails/times out while Deno exists: falls back to Deno (auto-loading on "unknown player").
        let (fb_deno_solves, fb_deno_loads) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let fb_solved = solve_with_priority(
            true,
            true,
            &sig,
            &n,
            || async { Err("web solver timed out".into()) },
            || async { Ok(()) },
            || {
                let attempt = fb_deno_solves.fetch_add(1, Ordering::SeqCst);
                async move {
                    if attempt == 0 {
                        Err("unknown player".into())
                    } else {
                        Ok(json!({"sig": {"raw_sig": "deno_sig"}, "n": {"raw_n": "deno_n"}}))
                    }
                }
            },
            || {
                fb_deno_loads.fetch_add(1, Ordering::SeqCst);
                async { Ok(()) }
            },
        )
        .await
        .unwrap();
        assert_eq!(fb_solved, (Some("deno_sig".into()), Some("deno_n".into())));
        assert_eq!((fb_deno_loads.load(Ordering::SeqCst), fb_deno_solves.load(Ordering::SeqCst)), (1, 2));

        // 4. Headless mode (no AppHandle): uses Deno directly; without Deno, returns "no JavaScript runtime".
        let headless = load_with_priority(false, true, || async { Err("unused".into()) }, || async { Ok(()) }).await;
        assert!(headless.is_ok());
        let none = load_with_priority(false, false, || async { Ok(()) }, || async { Ok(()) }).await;
        assert_eq!(none.unwrap_err(), "no JavaScript runtime");
    });
}

#[test]
fn native_solves_player_challenges_in_process_via_boa_without_webview_or_deno() {
    use std::sync::Arc;
    use std::time::Instant;
    use crate::resolve::Tools;
    use super::Session;

    let sample_player = Arc::new(
        r#"var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){if(window.location.hostname==="www.youtube.com"){this.m.s=this.m.s?this.m.s.split("").reverse().join(""):null;this.m.n=this.m.n?"ok_"+this.m.n:null}};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);"#
            .to_owned(),
    );

    let isolated_dir = std::env::temp_dir().join(format!(
        "seaow-inprocess-native-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&isolated_dir);
    let native_dir = isolated_dir.join("native");
    let native = Native::new(crate::auth::Auth::new(isolated_dir.clone()), native_dir.clone());

    // Headless zero-WebView zero-Deno mode: `app_handle()` is `None` and `tools.deno` is `None`.
    let tools = Tools { ytdlp: None, deno: None, cookies: None };
    let session = Session {
        client_version: "1.20261201.01.00".into(),
        visitor_data: String::new(),
        player_id: "5203c085".into(),
        sts: 20732,
        code: sample_player.clone(),
        at: Instant::now(),
        epoch: 0,
    };

    tauri::async_runtime::block_on(async {
        native
            .load_player_script(&tools, "5203c085", &sample_player)
            .await
            .expect("in-process boa_engine load must succeed in headless mode without WebView or Deno");
        assert_eq!(native.inprocess_solver.cached_player_count(), 1);
        assert!(!native_dir.join("solver.js").exists(), "Deno worker script must never be written");
        assert!(!native_dir.join("deno_cache").exists(), "Deno cache dir must never be created");

        let solved = native
            .solve(&tools, &session, Some("abcd".into()), Some("123".into()))
            .await
            .expect("in-process boa_engine solve must succeed");
        assert_eq!(solved, (Some("dcba".into()), Some("ok_123".into())));

        // Reset clears the in-process player cache; next solve auto-reloads from `session.code` in RAM.
        native.reset();
        assert_eq!(native.inprocess_solver.cached_player_count(), 0);
        let reloaded = native
            .solve(&tools, &session, Some("rust".into()), Some("777".into()))
            .await
            .expect("in-process boa_engine must auto-reload evicted player script");
        assert_eq!(reloaded, (Some("tsur".into()), Some("ok_777".into())));
        assert!(!native_dir.join("solver.js").exists());
    });

    let _ = std::fs::remove_dir_all(&isolated_dir);
}

#[test]
fn native_prioritizes_jit_runtimes_over_boa_and_csp_allows_isolated_worker_eval() {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Instant;
    use crate::resolve::Tools;
    use super::Session;

    let sample_player = Arc::new(
        r#"var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){if(window.location.hostname==="www.youtube.com"){this.m.s=this.m.s?this.m.s.split("").reverse().join(""):null;this.m.n=this.m.n?"ok_"+this.m.n:null}};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);"#
            .to_owned(),
    );
    let isolated_dir = std::env::temp_dir().join(format!(
        "seaow-jit-priority-native-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&isolated_dir);
    let native = Native::new(
        crate::auth::Auth::new(isolated_dir.clone()),
        isolated_dir.join("native"),
    );
    // When a JIT runtime (`has_app` or `tools.deno`) is configured, `boa_engine` must never run ahead of it.
    let tools = Tools {
        ytdlp: None,
        deno: Some(PathBuf::from("/nonexistent/deno-priority-check")),
        cookies: None,
    };
    let session = Session {
        client_version: "1.20261201.01.00".into(),
        visitor_data: String::new(),
        player_id: "5203c085".into(),
        sts: 20732,
        code: sample_player.clone(),
        at: Instant::now(),
        epoch: 0,
    };

    tauri::async_runtime::block_on(async {
        assert!(
            native.load_player_script(&tools, "5203c085", &sample_player).await.is_err(),
            "missing deno binary must error rather than blocking on boa_engine"
        );
        assert_eq!(native.inprocess_solver.cached_player_count(), 0);
        assert!(
            native.solve(&tools, &session, Some("abcd".into()), Some("123".into())).await.is_err(),
            "solve must not fall into boa_engine when a JIT runtime is configured"
        );
        assert_eq!(native.inprocess_solver.cached_player_count(), 0);
    });
    let _ = std::fs::remove_dir_all(&isolated_dir);

    for config_name in ["tauri.conf.json", "tauri.android.conf.json"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(config_name);
        let raw = std::fs::read_to_string(&path).expect("read tauri config");
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("parse tauri config");
        let csp = parsed
            .pointer("/app/security/csp")
            .and_then(serde_json::Value::as_str)
            .expect("csp string");
        let script_src = csp
            .split(';')
            .map(str::trim)
            .find(|d| d.starts_with("script-src "))
            .expect("script-src directive");
        assert!(script_src.contains("'self'"), "{config_name} script-src must include 'self'");
        assert!(
            script_src.contains("'unsafe-eval'"),
            "{config_name} script-src must allow 'unsafe-eval' for isolated solver.worker.ts"
        );
        assert!(
            !script_src.contains("'unsafe-inline'"),
            "{config_name} script-src must forbid 'unsafe-inline'"
        );
    }
}
