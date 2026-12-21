//! Comprehensive unit & live C-ABI tests for the Desktop pure-Rust audio engine (`seao_stream`,
//! `mpv_ffi`, `crossfade`, `audio`, and all 9 `desktop_audio_*` C-ABI ops).

use std::ffi::{CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{json, Value};

use crate::error::contains_jargon_or_sentinel;
use crate::ffi::{
    seaow_c_close, seaow_c_free_string, seaow_c_invoke, seaow_c_open,
};
use crate::offline::seao::{self, write_encrypted_blob, SEAO_HEADER_LEN};

use super::audio_deck::DeckSlot;
use super::crossfade::perceptual_mpv_volume;
use super::mpv_ffi::{
    candidate_library_paths, loadfile_uses_index_arg, scrub_diagnostic, zero_leak_mpv_options,
    MpvClient, MpvPolledEvent, MPV_API_LOADFILE_INDEX,
};
use super::seao_stream::{
    format_seao_uri, parse_seao_uri, seao_open_ro, volatile_zeroize, MpvStreamCbInfo,
    SeaoProtocolContext, SeaoStreamReader, MPV_ERROR_SUCCESS,
};
use super::test_singleton_lock;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "seaow_desktop_audio_{label}_{}_{seq}",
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
    assert_ne!(handle, 0, "seaow_c_open must succeed for temp dir");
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
fn seao_stream_decrypts_multi_chunk_seeks_rejects_tamper_wrong_key_and_zeroizes() {
    assert_eq!(parse_seao_uri("seao://dQw4w9WgXcQ"), Some("dQw4w9WgXcQ"));
    assert_eq!(
        format_seao_uri("track_01-ab"),
        Some("seao://track_01-ab".into())
    );
    assert_eq!(parse_seao_uri("seao://../etc/passwd"), None);
    assert_eq!(parse_seao_uri("https://example.com/foo"), None);
    assert_eq!(format_seao_uri("../escape"), None);

    let mut secret = [0xABu8; 32];
    volatile_zeroize(&mut secret);
    assert_eq!(secret, [0u8; 32]);

    let dir = temp_dir("seao");
    let path = dir.join("sample_track.seao");
    let account_key = [0x42u8; 32];

    let payload: Vec<u8> = (0..(150 * 1024))
        .map(|i| ((i * 29 + 7) & 0xff) as u8)
        .collect();
    write_encrypted_blob(&path, &account_key, &payload, "audio/mp4").unwrap();

    let mut reader = SeaoStreamReader::open_from_file(&path, &account_key).unwrap();
    assert_eq!(reader.payload_len(), payload.len() as u64);

    let mut collected = Vec::new();
    let mut buf = [0u8; 10_007];
    loop {
        let n = reader.read_into(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        collected.extend_from_slice(&buf[..n]);
    }
    assert_eq!(collected, payload);

    // Seek backwards across chunk boundary.
    assert_eq!(reader.seek_to(65_500).unwrap(), 65_500);
    let mut cross = [0u8; 256];
    let mut got = 0;
    while got < cross.len() {
        let n = reader.read_into(&mut cross[got..]).unwrap();
        assert!(n > 0);
        got += n;
    }
    assert_eq!(&cross[..], &payload[65_500..65_500 + 256]);

    // Out-of-bounds seek fails closed.
    assert!(reader.seek_to(payload.len() as u64 + 1).is_err());

    // Cancel halts subsequent reads and seeks.
    reader.cancel();
    assert!(reader.read_into(&mut cross).is_err());
    assert!(reader.seek_to(0).is_err());
    drop(reader);

    // Wrong account key fails header authentication immediately.
    let wrong_key = [0x99u8; 32];
    assert!(SeaoStreamReader::open_from_file(&path, &wrong_key).is_err());

    // Flip 1 bit inside chunk 0 ciphertext -> AEAD decryption rejects tampered chunk.
    let mut raw_bytes = fs::read(&path).unwrap();
    raw_bytes[SEAO_HEADER_LEN as usize + 17] ^= 0x01;
    fs::write(&path, &raw_bytes).unwrap();
    let mut tampered_reader = SeaoStreamReader::open_from_file(&path, &account_key).unwrap();
    let mut probe = [0u8; 64];
    assert!(tampered_reader.read_into(&mut probe).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mpv_zero_leak_options_arity_guard_candidates_and_scrub() {
    let opts = zero_leak_mpv_options();
    assert_eq!(opts.len(), 30);
    for required in [
        ("config", "no"),
        ("load-scripts", "no"),
        ("ytdl", "no"),
        ("vo", "null"),
        ("vid", "no"),
        ("audio-display", "no"),
        ("force-window", "no"),
        ("terminal", "no"),
        ("audio-client-name", "Seaow Music"),
    ] {
        assert!(opts.contains(&required), "missing zero-leak opt {required:?}");
    }

    assert!(!loadfile_uses_index_arg(MPV_API_LOADFILE_INDEX - 1));
    assert!(loadfile_uses_index_arg(MPV_API_LOADFILE_INDEX));
    assert!(loadfile_uses_index_arg((2 << 16) | 5));

    let candidates = candidate_library_paths(Some(std::path::Path::new("/confined/bin")));
    assert!(candidates
        .iter()
        .any(|p| p.components().any(|c| c.as_os_str() == "lib")));
    assert!(candidates.iter().any(|p| p.starts_with("/confined/bin")));
    assert!(!candidates
        .iter()
        .any(|p| p.to_string_lossy().contains("deno") || p.to_string_lossy().contains("yt-dlp")));

    let scrubbed = scrub_diagnostic(
        "failed loading https://rr3---sn.googlevideo.com/videoplayback?v=dQw4w9WgXcQ&id=1",
    );
    assert!(!scrubbed.contains("googlevideo.com"));
    assert!(!scrubbed.contains("dQw4w9WgXcQ"));

    // Optional live libmpv headless ao=null smoke check (succeeds if system libmpv is installed).
    if let Ok(client) = MpvClient::try_load_with_ao(None, Some("null")) {
        assert!(client.set_audio_filter("").is_ok());
        assert!(client.set_volume_float(50.0, false).is_ok());
        assert!(!client.is_eof_reached());
    }
}

#[test]
fn simulated_audio_lifecycle_clamps_inputs_filters_eq_and_emits_one_shot_ended() {
    let _lock = test_singleton_lock();
    let root = temp_dir("sim_lifecycle");
    let handle = open_handle(&root);

    // Pre-init poll_state and double stop never panic and return idle state.
    let idle = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(idle["ok"], true);
    assert_eq!(idle["data"]["initialized"], false);
    assert_eq!(idle["data"]["volume"], 78);
    assert_eq!(idle["data"]["muted"], false);
    assert_eq!(invoke(handle, "desktop_audio_stop", json!({}))["ok"], true);
    assert_eq!(invoke(handle, "desktop_audio_stop", json!({}))["ok"], true);

    // Handle == 0 is rejected cleanly for runtime-bound audio ops.
    for op in [
        "desktop_audio_init",
        "desktop_audio_load_resolved",
        "desktop_audio_crossfade_to",
    ] {
        let en = invoke(0, op, json!({"lang": "en"}));
        let fr = invoke(0, op, json!({"lang": "fr"}));
        assert_eq!(en["ok"], false, "op {op} must reject handle == 0");
        assert_eq!(fr["ok"], false);
        assert_ne!(en["message"], fr["message"]);
        assert_zero_jargon(en["message"].as_str().unwrap());
        assert_zero_jargon(fr["message"].as_str().unwrap());
    }

    // Init simulated deck with custom EQ settings.
    let init = invoke(
        handle,
        "desktop_audio_init",
        json!({
            "simulated": true,
            "audio": {
                "bands": [3.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.5, 2.0],
                "crossfade": true,
                "crossfadeSeconds": 4,
                "quality": "high",
                "normalize": true
            }
        }),
    );
    assert_eq!(init["ok"], true);
    assert_eq!(init["data"]["initialized"], true);
    assert_eq!(init["data"]["simulated"], true);
    assert_eq!(init["data"]["backend"], "simulated");
    let filter_chain = init["data"]["filterChain"].as_str().unwrap();
    assert!(filter_chain.contains("equalizer="));
    assert!(filter_chain.contains("loudnorm="));

    // Load a pre-resolved HTTPS stream (Shape B, matching Flutter M2).
    let load = invoke(
        handle,
        "desktop_audio_load_resolved",
        json!({
            "source": {
                "trackId": "dQw4w9WgXcQ",
                "isOffline": false,
                "url": "https://rr2---sn-demo.googlevideo.com/videoplayback?expire=1999999999",
                "userAgent": "SeaowTest/1.0"
            },
            "durationSecs": 120.0,
            "autoPlay": true
        }),
    );
    assert_eq!(load["ok"], true);
    assert_eq!(load["data"]["trackId"], "dQw4w9WgXcQ");
    assert_eq!(load["data"]["durationSecs"], 120.0);

    // First poll drains one-shot playbackRestarted; second poll sees false and advancing time.
    let p1 = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(p1["data"]["playing"], true);
    assert_eq!(p1["data"]["playbackRestarted"], true);
    assert_eq!(p1["data"]["ended"], false);
    std::thread::sleep(Duration::from_millis(60));
    let p2 = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(p2["data"]["playbackRestarted"], false);
    assert!(p2["data"]["positionSecs"].as_f64().unwrap() > 0.02);

    // Seek clamping (negative -> 0.0, overflow -> durationSecs, NaN rejected).
    let seek_low = invoke(handle, "desktop_audio_seek", json!({"positionSecs": -10.0}));
    assert_eq!(seek_low["ok"], true);
    assert_eq!(seek_low["data"]["positionSecs"], 0.0);
    let seek_hi = invoke(handle, "desktop_audio_seek", json!({"positionSecs": 999_999.0}));
    assert_eq!(seek_hi["ok"], true);
    assert_eq!(seek_hi["data"]["positionSecs"], 120.0);

    // Pause / resume and volume clamping (0..=100 canonical scale).
    assert_eq!(
        invoke(handle, "desktop_audio_set_playing", json!({"playing": false}))["data"]["playing"],
        false
    );
    let v_hi = invoke(handle, "desktop_audio_set_volume", json!({"volume": 255}));
    assert_eq!(v_hi["data"]["volume"], 100);
    let v_lo = invoke(
        handle,
        "desktop_audio_set_volume",
        json!({"volume": -5, "muted": true}),
    );
    assert_eq!(v_lo["data"]["volume"], 0);
    assert_eq!(v_lo["data"]["muted"], true);
    let v_ok = invoke(
        handle,
        "desktop_audio_set_volume",
        json!({"volume": 82, "muted": false}),
    );
    assert_eq!(v_ok["data"]["volume"], 82);
    assert_eq!(v_ok["data"]["muted"], false);

    // Apply settings generates sanitized filterChain and settings.
    let applied = invoke(
        handle,
        "desktop_audio_apply_settings",
        json!({
            "bandsDb": [20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -20.0],
            "crossfade": true,
            "crossfadeSeconds": 5,
            "quality": "high",
            "normalize": true
        }),
    );
    assert_eq!(applied["ok"], true);
    assert!(applied["data"]["filterChain"]
        .as_str()
        .unwrap()
        .contains("alimiter="));

    // Short track hits natural EOF -> one-shot ended == true, drained on next poll.
    let short_load = invoke(
        handle,
        "desktop_audio_load_resolved",
        json!({
            "source": {
                "trackId": "shortTrack1",
                "isOffline": false,
                "url": "https://rr2---sn-demo.googlevideo.com/videoplayback?expire=1999999999"
            },
            "durationSecs": 0.06,
            "autoPlay": true
        }),
    );
    assert_eq!(short_load["ok"], true);
    std::thread::sleep(Duration::from_millis(90));
    let eof_poll = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(eof_poll["data"]["ended"], true);
    assert_eq!(eof_poll["data"]["playing"], false);
    let after_eof = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(after_eof["data"]["ended"], false);

    assert_eq!(invoke(handle, "desktop_audio_stop", json!({}))["ok"], true);
    seaow_c_close(handle);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_audio_rejects_ssrf_urls_and_corrupt_offline_tracks_and_accepts_valid_seao() {
    let _lock = test_singleton_lock();
    let root = temp_dir("audio_security");
    let local_dir = root.join("local");
    fs::create_dir_all(&local_dir).unwrap();
    fs::write(local_dir.join("master.key"), [0x42u8; 32]).unwrap();
    fs::write(
        local_dir.join("identity.json"),
        json!({
            "authuser": "0",
            "page_id": null,
            "cookie_header": "SAPISID=test_sap_999; SID=abc",
            "sapisid": "test_sap_999",
            "cookie_scope_version": 1,
            "name": "Test Listener"
        })
        .to_string(),
    )
    .unwrap();

    let handle = open_handle(&root);
    assert_eq!(
        invoke(handle, "desktop_audio_init", json!({"simulated": true}))["ok"],
        true
    );

    // SSRF / non-YouTube URLs must be rejected before reaching libmpv.
    for bad_url in [
        "http://127.0.0.1:8080/internal",
        "file:///etc/passwd",
        "https://evil.example/audio.mp3",
    ] {
        let res = invoke(
            handle,
            "desktop_audio_load_resolved",
            json!({
                "source": {
                    "trackId": "safeTrack01",
                    "isOffline": false,
                    "url": bad_url
                },
                "durationSecs": 60.0
            }),
        );
        assert_eq!(res["ok"], false, "URL {bad_url} must be rejected");
        assert_zero_jargon(res["message"].as_str().unwrap());
    }

    // Missing/corrupt offline .seao returns zero-jargon localized EN & FR errors.
    for lang in ["en", "fr"] {
        let res = invoke(
            handle,
            "desktop_audio_load_resolved",
            json!({
                "lang": lang,
                "source": {
                    "trackId": "missingOffline01",
                    "isOffline": true
                },
                "durationSecs": 180.0
            }),
        );
        assert_eq!(res["ok"], false);
        assert_zero_jargon(res["message"].as_str().unwrap());
    }

    // Valid authenticated offline .seao container loads cleanly via both Shape B and Shape A!
    let rt = crate::ffi::c_api::lookup_handle_for_test(handle).unwrap();
    let vault_key = rt
        .inner_runtime()
        .offline_vault_key()
        .expect("signed-in runtime must derive vault key");
    let seao_path = rt.inner_runtime().offline.track_path("offlineOk01");
    seao::write_encrypted_blob(&seao_path, &vault_key, b"fake-aac-audio-bytes", "audio/mp4")
        .unwrap();

    let ok_offline = invoke(
        handle,
        "desktop_audio_load_resolved",
        json!({
            "source": {
                "trackId": "offlineOk01",
                "isOffline": true
            },
            "durationSecs": 95.0,
            "autoPlay": true
        }),
    );
    assert_eq!(ok_offline["ok"], true);
    assert_eq!(ok_offline["data"]["isOffline"], true);

    // Shape A (Rust-resolved trackId) also resolves offline-first with zero network!
    let ok_shape_a = invoke(
        handle,
        "desktop_audio_load_resolved",
        json!({
            "trackId": "offlineOk01",
            "quality": "high",
            "durationSecs": 95.0,
            "autoPlay": true
        }),
    );
    assert_eq!(ok_shape_a["ok"], true);
    assert_eq!(ok_shape_a["data"]["isOffline"], true);

    seaow_c_close(handle);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn dual_deck_equal_power_crossfade_ramps_pauses_completes_and_aborts_cleanly() {
    let _lock = test_singleton_lock();
    let root = temp_dir("crossfade");
    let handle = open_handle(&root);
    assert_eq!(
        invoke(handle, "desktop_audio_init", json!({"simulated": true}))["ok"],
        true
    );

    let url_a = "https://rr1---sn-demo.googlevideo.com/videoplayback?expire=1999999999&a=1";
    let url_b = "https://rr2---sn-demo.googlevideo.com/videoplayback?expire=1999999999&b=2";
    let url_c = "https://rr3---sn-demo.googlevideo.com/videoplayback?expire=1999999999&c=3";

    // Zero crossfade duration -> instant cut, never hangs.
    let _ = invoke(
        handle,
        "desktop_audio_load_resolved",
        json!({"source": {"trackId": "trkA0000001", "isOffline": false, "url": url_a}, "durationSecs": 120.0, "autoPlay": true}),
    );
    let cut_zero = invoke(
        handle,
        "desktop_audio_crossfade_to",
        json!({"source": {"trackId": "trkB0000002", "isOffline": false, "url": url_b}, "durationSecs": 120.0, "crossfadeSeconds": 0}),
    );
    assert_eq!(cut_zero["ok"], true);
    assert_eq!(cut_zero["data"]["active"], false);

    // Paused playback -> instant cut, never hangs.
    assert_eq!(
        invoke(handle, "desktop_audio_set_playing", json!({"playing": false}))["data"]["playing"],
        false
    );
    let cut_paused = invoke(
        handle,
        "desktop_audio_crossfade_to",
        json!({"source": {"trackId": "trkA0000001", "isOffline": false, "url": url_a}, "durationSecs": 120.0, "crossfadeSeconds": 2}),
    );
    assert_eq!(cut_paused["ok"], true);
    assert_eq!(cut_paused["data"]["active"], false);

    // Resume playing -> real dual-deck equal-power crossfade ramps and completes.
    assert_eq!(
        invoke(handle, "desktop_audio_set_playing", json!({"playing": true}))["data"]["playing"],
        true
    );
    let fade_start = invoke(
        handle,
        "desktop_audio_crossfade_to",
        json!({"source": {"trackId": "trkB0000002", "isOffline": false, "url": url_b}, "durationSecs": 140.0, "crossfadeSeconds": 0.28}),
    );
    assert_eq!(fade_start["ok"], true);
    assert_eq!(fade_start["data"]["active"], true);

    std::thread::sleep(Duration::from_millis(90));
    let mid = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(mid["data"]["crossfading"], true);
    assert_eq!(mid["data"]["trackId"], "trkB0000002");

    let rt = crate::ffi::c_api::lookup_handle_for_test(handle).unwrap();
    if let Some((out_g, in_g)) = rt.desktop_audio().debug_crossfade_gains() {
        assert!(((out_g * out_g + in_g * in_g) - 1.0).abs() < 1e-6);
    }
    let (v0, v1) = rt.desktop_audio().debug_simulated_deck_volumes();
    assert!(v0.is_some() && v1.is_some(), "both decks must be allocated during fade");

    // Pause freezes crossfade; resume completes it.
    let _ = invoke(handle, "desktop_audio_set_playing", json!({"playing": false}));
    let frozen_gains = rt.desktop_audio().debug_crossfade_gains();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(rt.desktop_audio().debug_crossfade_gains(), frozen_gains);

    let _ = invoke(handle, "desktop_audio_set_playing", json!({"playing": true}));
    std::thread::sleep(Duration::from_millis(320));
    let done = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(done["data"]["crossfading"], false);
    assert_eq!(done["data"]["trackId"], "trkB0000002");
    assert_eq!(done["data"]["playing"], true);

    // Seeking mid-fade aborts cleanly without deadlock.
    let fade2 = invoke(
        handle,
        "desktop_audio_crossfade_to",
        json!({"source": {"trackId": "trkC0000003", "isOffline": false, "url": url_c}, "durationSecs": 140.0, "crossfadeSeconds": 2.0}),
    );
    assert_eq!(fade2["data"]["active"], true);
    let seek_abort = invoke(handle, "desktop_audio_seek", json!({"positionSecs": 15.0}));
    assert_eq!(seek_abort["ok"], true);
    let after_abort = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!(after_abort["data"]["crossfading"], false);

    seaow_c_close(handle);
    let _ = fs::remove_dir_all(&root);
}

fn wait_until_stepper_exits(ctrl: &super::audio::DesktopAudioController) {
    for _ in 0..30 {
        if ctrl.debug_stepper_weak_count() == 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(ctrl.debug_stepper_weak_count(), 0, "stepper thread leaked");
}

#[test]
fn outgoing_eof_mid_crossfade_and_short_incoming_eof_complete_cleanly() {
    let _lock = test_singleton_lock();
    let root = temp_dir("cf_eof");
    let handle = open_handle(&root);
    assert_eq!(invoke(handle, "desktop_audio_init", json!({"simulated": true}))["ok"], true);
    let rt = crate::ffi::c_api::lookup_handle_for_test(handle).unwrap();
    let full_vol = perceptual_mpv_volume(78, false);
    let url = "https://rr1---sn-demo.googlevideo.com/videoplayback?expire=1999999999";
    let load_trk = |id: &str, dur: f64| {
        let r = invoke(handle, "desktop_audio_load_resolved", json!({"source": {"trackId": id, "isOffline": false, "url": url}, "durationSecs": dur, "autoPlay": true}));
        assert_eq!(r["ok"], true);
    };
    let cf_to = |id: &str, dur: f64, fade: f64| {
        let r = invoke(handle, "desktop_audio_crossfade_to", json!({"source": {"trackId": id, "isOffline": false, "url": url}, "durationSecs": dur, "crossfadeSeconds": fade}));
        assert_eq!(r["data"]["active"], true);
    };

    // 1. Outgoing EOF during Ramping completes smoothly to full volume and exits stepper thread.
    load_trk("outRamp01", 0.05);
    cf_to("inRamp01", 180.0, 0.22);
    std::thread::sleep(Duration::from_millis(360));
    let p1 = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!((&p1["data"]["crossfading"], &p1["data"]["playing"], &p1["data"]["trackId"]), (&json!(false), &json!(true), &json!("inRamp01")));
    assert!((rt.desktop_audio().debug_active_simulated_volume().unwrap() - full_vol).abs() < 1e-6);
    wait_until_stepper_exits(rt.desktop_audio());

    // 2. Outgoing EOF during WaitingForIncoming still ramps to full volume once incoming loads.
    load_trk("outWait01", 0.05);
    cf_to("inWait01", 180.0, 0.20);
    rt.desktop_audio().debug_set_crossfade_waiting(true);
    std::thread::sleep(Duration::from_millis(90));
    assert_eq!(invoke(handle, "desktop_audio_poll_state", json!({}))["data"]["crossfading"], true);
    rt.desktop_audio().debug_set_crossfade_waiting(false);
    std::thread::sleep(Duration::from_millis(340));
    let p2 = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!((&p2["data"]["crossfading"], &p2["data"]["playing"], &p2["data"]["trackId"]), (&json!(false), &json!(true), &json!("inWait01")));
    assert!((rt.desktop_audio().debug_active_simulated_volume().unwrap() - full_vol).abs() < 1e-6);
    wait_until_stepper_exits(rt.desktop_audio());

    // 3. Short incoming natural EOF mid-crossfade completes without rollback and preserves ended=true.
    load_trk("outLong01", 180.0);
    cf_to("inShort01", 0.06, 0.45);
    std::thread::sleep(Duration::from_millis(140));
    let p3 = invoke(handle, "desktop_audio_poll_state", json!({}));
    assert_eq!((&p3["data"]["crossfading"], &p3["data"]["trackId"], &p3["data"]["ended"], &p3["data"]["playing"]), (&json!(false), &json!("inShort01"), &json!(true), &json!(false)));
    wait_until_stepper_exits(rt.desktop_audio());

    seaow_c_close(handle);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn seao_ffi_zero_len_null_read_and_deck_switch_event_race_are_safe() {
    let _lock = test_singleton_lock();
    let root = temp_dir("ffi_zero_read");
    let local_dir = root.join("local");
    fs::create_dir_all(&local_dir).unwrap();
    fs::write(local_dir.join("master.key"), [0x42u8; 32]).unwrap();
    fs::write(
        local_dir.join("identity.json"),
        json!({"authuser": "0", "page_id": null, "cookie_header": "SAPISID=sap1; SID=s", "sapisid": "sap1", "cookie_scope_version": 1, "name": "T"}).to_string(),
    ).unwrap();
    let handle = open_handle(&root);
    let rt = crate::ffi::c_api::lookup_handle_for_test(handle).unwrap();
    let vault_key = rt.inner_runtime().offline_vault_key().unwrap();
    let seao_path = rt.inner_runtime().offline.track_path("ffiNullRead01");
    seao::write_encrypted_blob(&seao_path, &vault_key, b"0123456789abcdef", "audio/mp4").unwrap();

    let mut ctx = SeaoProtocolContext { runtime: std::sync::Arc::clone(rt.inner_runtime()) };
    let uri = CString::new("seao://ffiNullRead01").unwrap();
    let mut info = MpvStreamCbInfo {
        cookie: std::ptr::null_mut(),
        read_fn: None, seek_fn: None, size_fn: None, close_fn: None, cancel_fn: None,
    };
    let rc = unsafe {
        seao_open_ro((&mut ctx as *mut SeaoProtocolContext).cast(), uri.as_ptr() as *mut std::ffi::c_char, &mut info)
    };
    assert_eq!(rc, MPV_ERROR_SUCCESS);
    let read_fn = info.read_fn.unwrap();
    assert_eq!(unsafe { read_fn(info.cookie, std::ptr::null_mut(), 0) }, 0);
    assert_eq!(unsafe { read_fn(info.cookie, std::ptr::null_mut(), 16) }, -1);
    assert_eq!(unsafe { info.size_fn.unwrap()(info.cookie) }, 16);
    unsafe { info.cancel_fn.unwrap()(info.cookie) };
    assert_eq!(unsafe { read_fn(info.cookie, std::ptr::null_mut(), 0) }, -1);
    unsafe { info.close_fn.unwrap()(info.cookie) };

    // DeckSlot track-switch event race: stale EndFileStop/EndFileEof ignored while awaiting StartFile.
    let mut slot = DeckSlot::new_simulated(std::time::Instant::now());
    (slot.has_live_stream, slot.awaiting_start_file, slot.loading, slot.playing) = (true, true, true, true);
    slot.apply_mpv_event(MpvPolledEvent::EndFileStop);
    slot.apply_mpv_event(MpvPolledEvent::EndFileEof);
    assert!(slot.has_live_stream && slot.loading && !slot.pending_ended && slot.playing);
    slot.apply_mpv_event(MpvPolledEvent::StartFile);
    assert!(!slot.awaiting_start_file && slot.has_live_stream);
    slot.apply_mpv_event(MpvPolledEvent::FileLoaded);
    assert!(slot.loaded && !slot.loading && slot.pending_restarted);
    slot.apply_mpv_event(MpvPolledEvent::EndFileEof);
    assert!(!slot.has_live_stream && !slot.playing && slot.pending_ended);
    slot.apply_mpv_event(MpvPolledEvent::EndFileError(-13));
    let (en, fr) = (slot.localized_error("en").unwrap(), slot.localized_error("fr").unwrap());
    assert_ne!(en, fr);
    assert_zero_jargon(&en);
    assert_zero_jargon(&fr);

    seaow_c_close(handle);
    let _ = fs::remove_dir_all(&root);
}
