//! Unit tests for libmpv options, log scrubbing, mid-track stream recovery,
//! loopback HTTP reconnect, and WebAudio telemetry state transitions.

use std::{
    ffi::CStr,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde_json::json;

use super::mpv::*;
use super::playback::*;
use super::web_report::*;
use super::*;

#[test]
fn file_options_turn_the_hook_off_and_quote_the_user_agent() {
    assert_eq!(file_options(None, None), "ytdl=no");
    assert_eq!(
        file_options(Some("A (B, C)"), None),
        "ytdl=no,user-agent=%8%A (B, C)"
    );
    assert_eq!(
        file_options(None, Some(" Dérive, live ")),
        "ytdl=no,force-media-title=%13%Dérive, live"
    );
}

#[test]
fn a_clip_gets_its_own_audio_and_start_position() {
    assert_eq!(
        video_options("UA", None, None, None),
        "ytdl=no,user-agent=%2%UA"
    );
    assert_eq!(
        video_options(
            "UA",
            Some("https://a/b?x=1,2"),
            Some("T"),
            Some(12.5)
        ),
        "ytdl=no,force-media-title=%1%T,user-agent=%2%UA,audio-file=%17%https://a/b?x=1,2,start=12.50"
    );
    assert_eq!(
        with_start("ytdl=no".into(), Some(0.2)),
        "ytdl=no",
        "a restart near the beginning is not worth a seek"
    );
}

#[test]
fn volume_follows_a_square_curve() {
    assert_eq!(mpv_volume(100.0, false), 100.0);
    assert_eq!(mpv_volume(50.0, false), 25.0);
    assert_eq!(mpv_volume(0.0, false), 0.0);
    assert_eq!(mpv_volume(80.0, true), 0.0);
    assert_eq!(mpv_volume(500.0, false), 100.0, "clamped");
    assert_eq!(mpv_volume(-5.0, false), 0.0, "clamped");
}

#[test]
fn only_plausible_video_ids_are_accepted() {
    assert!(valid_video_id("dQw4w9WgXcQ") && valid_video_id("a-b_c1234"));
    assert!(
        !valid_video_id("")
            && !valid_video_id("abc")
            && !valid_video_id("a b c d e f")
            && !valid_video_id("x;rm -rf /")
    );
    assert!(!valid_video_id("https://evil.example/x"));
}

#[test]
fn video_ids_are_removed_from_log_text() {
    assert_eq!(
        scrub("ERROR: https://music.youtube.com/watch?v=dQw4w9WgXcQ unavailable"),
        "ERROR: https://music.youtube.com/watch?v=\u{2026} unavailable"
    );
    assert_eq!(scrub("nothing to hide"), "nothing to hide");
    assert_eq!(
        scrub("Failed to open https://rr2---sn-x.googlevideo.com/videoplayback?ip=1.2.3.4&id=o-A."),
        "Failed to open <stream address>"
    );
    assert_eq!(scrub("a v= b"), "a v= b");
}

/// Plays a real track through libmpv and yt-dlp. Needs the network, `SEAOW_LIBMPV` and
/// `SEAOW_YTDLP`: `SEAOW_MPV_AO=null cargo test -p seaow-music --lib live_playback -- --ignored --nocapture`.
#[test]
#[ignore = "uses the network and libmpv"]
fn live_playback_reaches_a_position() {
    let engine = Engine::load(None).expect("libmpv could not be loaded");
    engine
        .command(&[
            "loadfile",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "replace",
        ])
        .unwrap();
    let (mut loaded, mut best, mut duration) = (false, 0.0f64, 0.0f64);
    for _ in 0..60 {
        let event = unsafe { &*(engine.api.wait_event)(engine.handle, 1.0) };
        match event.id {
            EVENT_FILE_LOADED => loaded = true,
            EVENT_END_FILE => {
                let end = unsafe { &*(event.data as *const MpvEndFile) };
                panic!(
                    "playback ended early: reason {} error {}",
                    end.reason,
                    engine.error(end.error)
                );
            }
            EVENT_LOG_MESSAGE => {
                let m = unsafe { &*(event.data as *const MpvLogMessage) };
                println!(
                    "mpv: {}",
                    scrub(&unsafe { CStr::from_ptr(m.text) }.to_string_lossy())
                );
            }
            EVENT_PROPERTY_CHANGE => {
                let p = unsafe { &*(event.data as *const MpvProperty) };
                let name = unsafe { CStr::from_ptr(p.name) }
                    .to_string_lossy()
                    .into_owned();
                if p.format == FORMAT_DOUBLE && !p.data.is_null() {
                    let v = unsafe { *(p.data as *const f64) };
                    if name == "time-pos" {
                        best = best.max(v)
                    } else if name == "duration" {
                        duration = v
                    }
                }
            }
            _ => {}
        }
        if loaded && best > 1.5 {
            break;
        }
    }
    println!("loaded={loaded} position={best:.2}s duration={duration:.1}s");
    assert!(loaded && best > 1.0, "no audio position reached");
}

#[test]
fn missing_library_is_reported_not_fatal() {
    // The test machine may or may not have libmpv; either way loading must not panic.
    let _ = Engine::load(None);
}

#[test]
fn mpv_buffering_and_reconnect_options_prevent_oscillation_while_keeping_fast_startup() {
    let base = mpv_base_options();
    let tuning = mpv_stream_tuning_options();
    let find_opt = |key: &str| -> Option<String> {
        tuning
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| (*v).to_owned())
            .or_else(|| base.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone()))
    };

    assert_eq!(find_opt("cache-pause-initial").as_deref(), Some("no"));
    assert_eq!(find_opt("demuxer-lavf-probesize").as_deref(), Some("65536"));
    assert_eq!(
        find_opt("demuxer-lavf-analyzeduration").as_deref(),
        Some("0.1")
    );

    let pause_wait: f64 = find_opt("cache-pause-wait").unwrap().parse().unwrap();
    assert!(
        pause_wait >= 1.5,
        "cache-pause-wait must be >= 1.5s, got {pause_wait}"
    );

    let readahead: u64 = find_opt("demuxer-readahead-secs").unwrap().parse().unwrap();
    assert!(
        readahead >= 120,
        "demuxer-readahead-secs must be >= 120s, got {readahead}"
    );

    let lavf = find_opt("stream-lavf-o").unwrap();
    for flag in [
        "reconnect=1",
        "reconnect_streamed=1",
        "reconnect_on_network_error=1",
        "reconnect_delay_max=5",
    ] {
        assert!(lavf.contains(flag), "stream-lavf-o missing {flag}: {lavf}");
    }
}

#[test]
fn midtrack_error_recovery_is_bounded_and_preserves_position_and_cancellation() {
    let mut playing = Some("track123".to_owned());
    let mut meta = TrackMeta {
        title: Some("Song".into()),
        request: 7,
        retries: 0,
        recovery_pos: None,
        offline: false,
        started: true,
    };

    // Inactive slot errors are ignored without touching state.
    assert_eq!(
        decide_end_error_recovery(1, 0, 7, false, 42.0, &mut playing, &mut meta),
        RecoveryDecision::IgnoreStale
    );
    assert_eq!(playing.as_deref(), Some("track123"));

    // First mid-track error captures playback position and schedules recovery.
    assert_eq!(
        decide_end_error_recovery(0, 0, 7, false, 83.4, &mut playing, &mut meta),
        RecoveryDecision::Recover {
            id: "track123".into(),
            title: Some("Song".into()),
            request: 7,
            attempt: 1,
            resume_pos: Some(83.4),
        }
    );

    // Second error before reaching position preserves previous recovery_pos.
    assert_eq!(
        decide_end_error_recovery(0, 0, 7, false, 0.0, &mut playing, &mut meta),
        RecoveryDecision::Recover {
            id: "track123".into(),
            title: Some("Song".into()),
            request: 7,
            attempt: 2,
            resume_pos: Some(83.4),
        }
    );

    // Third error exceeds MAX_MIDTRACK_RECOVERIES and surfaces error while clearing playing.
    assert_eq!(
        decide_end_error_recovery(0, 0, 7, false, 83.4, &mut playing, &mut meta),
        RecoveryDecision::EmitError {
            id: Some("track123".into())
        }
    );
    assert!(playing.is_none());

    // Stale request id (user switched track while awaiting resolve) is ignored cleanly without emitting error.
    let mut playing2 = Some("oldTrack".into());
    let mut meta2 = TrackMeta {
        title: None,
        request: 7,
        retries: 0,
        recovery_pos: None,
        offline: false,
        started: true,
    };
    assert_eq!(
        decide_end_error_recovery(0, 0, 8, false, 12.0, &mut playing2, &mut meta2),
        RecoveryDecision::IgnoreStale
    );
    assert!(playing2.is_none());

    // Queued END_ERROR from a replaced track before EVENT_START_FILE of the new track
    // leaves the new track's `playing` intact and ignores the stale error.
    let mut playing3 = Some("newReadyTrack".into());
    let mut meta3 = TrackMeta {
        title: Some("New".into()),
        request: 9,
        retries: 0,
        recovery_pos: None,
        offline: false,
        started: false,
    };
    assert_eq!(
        decide_end_error_recovery(0, 0, 9, false, 45.0, &mut playing3, &mut meta3),
        RecoveryDecision::IgnoreStale
    );
    assert_eq!(playing3.as_deref(), Some("newReadyTrack"));
    assert_eq!(meta3.retries, 0);

    // Once EVENT_START_FILE flips `started = true`, a genuine error on the new track recovers normally.
    meta3.started = true;
    assert_eq!(
        decide_end_error_recovery(0, 0, 9, false, 10.0, &mut playing3, &mut meta3),
        RecoveryDecision::Recover {
            id: "newReadyTrack".into(),
            title: Some("New".into()),
            request: 9,
            attempt: 1,
            resume_pos: Some(10.0),
        }
    );

    // Incoming crossfade slot END_ERROR emits error directly instead of spawning recovery that
    // could race with fade() rollback and wedge UI buffering/crossing state.
    let mut playing4 = Some("crossfadeTrack".into());
    let mut meta4 = TrackMeta {
        title: Some("Next".into()),
        request: 10,
        retries: 0,
        recovery_pos: None,
        offline: false,
        started: true,
    };
    assert_eq!(
        decide_end_error_recovery(1, 1, 10, true, 0.0, &mut playing4, &mut meta4),
        RecoveryDecision::EmitError {
            id: Some("crossfadeTrack".into())
        }
    );
    assert!(playing4.is_none());
}

#[test]
fn loopback_resetting_http_stream_recovers_cleanly_in_libmpv() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let Ok(engine) = Engine::load_with_ao(None, Some("null")) else {
        // Headless container without libmpv installed: options & recovery state tests above still validate R2.
        return;
    };

    // Build a valid 3-second 8kHz 16-bit mono PCM WAV in memory (~48 KB).
    let sample_rate: u32 = 8000;
    let num_samples: u32 = sample_rate * 3;
    let data_len: u32 = num_samples * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.resize(44 + data_len as usize, 0);

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let req_count = Arc::new(AtomicUsize::new(0));
    let stop_server = Arc::new(AtomicBool::new(false));
    let req_count_srv = req_count.clone();
    let stop_srv = stop_server.clone();

    let server = std::thread::spawn(move || {
        let _ = listener.set_nonblocking(true);
        while !stop_srv.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buf = [0u8; 2048];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        continue;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let start_byte = req
                        .lines()
                        .find_map(|l| {
                            let lower = l.to_ascii_lowercase();
                            lower
                                .strip_prefix("range: bytes=")
                                .and_then(|r| r.split('-').next())
                                .and_then(|s| s.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0)
                        .min(wav.len());
                    let attempt = req_count_srv.fetch_add(1, Ordering::SeqCst);
                    let total = wav.len();
                    if start_byte > 0 {
                        let body = &wav[start_byte..];
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/wav\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start_byte}-{}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            total - 1,
                            body.len()
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(body);
                    } else if attempt == 0 {
                        // First request: advertise full Content-Length, send only ~1.0s (16 KB), then drop TCP mid-stream!
                        let cut = 16_044.min(total);
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nAccept-Ranges: bytes\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(&wav[..cut]);
                        let _ = stream.flush();
                        drop(stream);
                    } else {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nAccept-Ranges: bytes\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(&wav);
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    let url = format!("http://127.0.0.1:{port}/test.wav");
    engine
        .command(&["loadfile", &url, "replace", "-1", "ytdl=no"])
        .unwrap();

    let (mut loaded, mut reached_eof, mut best_pos) = (false, false, 0.0f64);
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let ptr = unsafe { (engine.api.wait_event)(engine.handle, 0.2) };
        if ptr.is_null() {
            continue;
        }
        let event = unsafe { &*ptr };
        match event.id {
            EVENT_FILE_LOADED => loaded = true,
            EVENT_END_FILE if !event.data.is_null() => {
                let end = unsafe { &*(event.data as *const MpvEndFile) };
                if end.reason == END_EOF {
                    reached_eof = true;
                    break;
                } else if end.reason == END_ERROR {
                    stop_server.store(true, Ordering::Relaxed);
                    let _ = server.join();
                    panic!(
                        "libmpv failed on transient reset stream: {}",
                        engine.error(end.error)
                    );
                }
            }
            EVENT_PROPERTY_CHANGE if !event.data.is_null() => {
                let p = unsafe { &*(event.data as *const MpvProperty) };
                if !p.name.is_null() && !p.data.is_null() && p.format == FORMAT_DOUBLE {
                    let name = unsafe { CStr::from_ptr(p.name) }.to_string_lossy();
                    if name == "time-pos" {
                        best_pos = best_pos.max(unsafe { *(p.data as *const f64) });
                    }
                }
            }
            _ => {}
        }
    }

    stop_server.store(true, Ordering::Relaxed);
    let _ = server.join();
    assert!(loaded, "stream never loaded");
    assert!(
        reached_eof || best_pos >= 2.2,
        "expected smooth HTTP reconnect past the 1s TCP drop (requests={}, best_pos={best_pos:.2}s, reached_eof={reached_eof})",
        req_count.load(Ordering::SeqCst)
    );
}

#[test]
fn web_mode_track_and_clip_transitions_emit_loading_instead_of_stop_before_resolve() {
    let (web_engine_ev, playback_ev) = player_load_web_pre_resolve_events("trackNext01");
    assert_eq!(web_engine_ev, json!({"op": "loading", "id": "trackNext01"}));
    assert_eq!(playback_ev, json!({"type": "loading", "id": "trackNext01"}));

    // Video-mode cold clip lookup in web_mode must emit op:"loading" (never op:"stop")
    // so Android WakeLock/WifiLock remain held across ytm.video_of + resolve_video.
    assert_eq!(
        clip_transition_web_event(true, "trackClip01", None, None),
        Some(json!({"op": "loading", "id": "trackClip01"}))
    );
    let cached_clip = Some("clipVid99".to_owned());
    assert_eq!(
        clip_transition_web_event(true, "trackClip01", Some(&cached_clip), None),
        Some(json!({"op": "loading", "id": "trackClip01"}))
    );
    let cached_no_clip: Option<String> = None;
    assert_eq!(
        clip_transition_web_event(true, "trackClip01", Some(&cached_no_clip), None),
        None
    );
    assert_eq!(
        clip_transition_web_event(true, "trackClip01", None, Some(15.0)),
        None
    );
    assert_eq!(
        clip_transition_web_event(false, "trackClip01", None, None),
        None
    );
}

#[test]
fn web_report_includes_active_id_and_rejects_stale_reports() {
    let playing = Mutex::new(Some("trackA".to_owned()));
    let ping = Mutex::new(Some(
        "https://music.youtube.com/api/stats/playback".to_owned(),
    ));
    let snapshot = Mutex::new(Snapshot::default());

    // Stale track report is ignored without mutating snapshot or emitting events.
    let stale = apply_web_report(
        &playing,
        &ping,
        &snapshot,
        "ended",
        Some("trackOld"),
        None,
        None,
        None,
        None,
        None,
        None,
    );
    assert_eq!(stale, WebReportEffects::default());

    let loading = apply_web_report(
        &playing,
        &ping,
        &snapshot,
        "loading",
        Some("trackA"),
        None,
        None,
        None,
        None,
        None,
        None,
    );
    assert_eq!(
        loading.event,
        Some(json!({"type": "loading", "id": "trackA"}))
    );
    assert!(locked(&snapshot).active);
    assert!(!locked(&snapshot).loaded);

    let loaded = apply_web_report(
        &playing,
        &ping,
        &snapshot,
        "loaded",
        Some("trackA"),
        None,
        Some(185.0),
        None,
        None,
        None,
        None,
    );
    assert_eq!(
        loaded.event,
        Some(json!({"type": "loaded", "id": "trackA"}))
    );
    assert!(locked(&snapshot).loaded);
    assert_eq!(locked(&snapshot).duration, 185.0);

    let pos = apply_web_report(
        &playing,
        &ping,
        &snapshot,
        "position",
        Some("trackA"),
        Some(9.5),
        Some(185.0),
        None,
        None,
        None,
        None,
    );
    assert_eq!(
        pos.event,
        Some(json!({"type": "position", "position": 9.5, "duration": 185.0, "id": "trackA"}))
    );
    assert_eq!(
        pos.ping_url.as_deref(),
        Some("https://music.youtube.com/api/stats/playback")
    );

    let ended = apply_web_report(
        &playing,
        &ping,
        &snapshot,
        "ended",
        Some("trackA"),
        None,
        None,
        None,
        None,
        None,
        None,
    );
    assert_eq!(ended.event, Some(json!({"type": "ended", "id": "trackA"})));
    assert!(!locked(&snapshot).active);
    assert!(!locked(&snapshot).loaded);

    let err = apply_web_report(
        &playing,
        &ping,
        &snapshot,
        "error",
        Some("trackA"),
        None,
        None,
        None,
        None,
        Some("stream_failed".into()),
        None,
    );
    assert_eq!(
        err.event,
        Some(json!({"type": "error", "message": "stream_failed", "id": "trackA"}))
    );
    assert_eq!(err.invalidate_id.as_deref(), Some("trackA"));
    assert!(locked(&playing).is_none());

    // When no track is active and id is omitted, id is cleanly omitted from emitted payload.
    let idless_ended = apply_web_report(
        &playing, &ping, &snapshot, "ended", None, None, None, None, None, None, None,
    );
    assert_eq!(idless_ended.event, Some(json!({"type": "ended"})));
}
