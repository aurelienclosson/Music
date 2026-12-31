//! Comprehensive unit & live C-ABI tests for Desktop OS services (`storage`, `instance`,
//! `browser_auth`, `media_transport`, `discord_ipc`, `autostart`).

use std::ffi::{CStr, CString};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use crate::error::contains_jargon_or_sentinel;
use crate::ffi::{seaow_c_free_string, seaow_c_invoke};

use super::autostart::{build_autostart_command, build_windows_registry_args};
use super::browser_auth::{
    build_browser_launch_args, build_firefox_launch_args, build_target_command_args,
    cleanup_ephemeral_auth_dirs, create_ephemeral_profile_dir, detect_snap_name_for_path,
    install_test_cancel_slot_for_test, map_browser_auth_err, BrowserAuthError,
    BrowserLaunchTarget, BrowserProtocol, BrowserSandbox, EphemeralBrowserGuard,
    GOOGLE_YTM_SIGN_IN_URL,
};
use super::discord_ipc::{
    build_set_activity_payload, decode_ipc_frame, encode_ipc_frame, sanitize_https_cover_url,
    DiscordCardPreferences, DiscordIpcClient, DiscordIpcOpcode, DiscordPresenceInput,
    DEFAULT_DISCORD_APP_ID,
};
use super::instance::release_all_instance_guards;
use super::media_transport::{
    global_media_bridge, map_souvlaki_event, sanitize_cover_url, MediaBackendKind,
    MediaTransportCommand, OsMediaIdentity,
};
use super::storage::{ReleaseChannel, StorageBanner, FORBIDDEN_EXTERNAL_DIRS};
use super::test_singleton_lock;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "seaow_desktop_plat_{label}_{}_{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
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
fn storage_paths_and_settings_enforce_keep_in_tray_false_themes_and_secret_scrub() {
    let _lock = test_singleton_lock();
    let root = temp_dir("storage");
    let cfg_dir = root.join("config");
    let loc_dir = root.join("local");

    // Channel isolation check without writing into real $HOME.
    for (chan, folder, label) in [
        ("release", "Music", "Stable"),
        ("beta", "Music Beta", "Beta"),
        ("nightly", "Music Nightly", "Nightly"),
        ("ptb", "Music PTB", "PTB"),
        ("canary", "Music Canary", "Canary"),
    ] {
        let res = invoke(
            0,
            "desktop_storage_paths",
            json!({ "channel": chan, "ensureDirs": false }),
        );
        assert_eq!(res["ok"], true);
        let data = &res["data"];
        assert_eq!(data["channel"], chan);
        assert_eq!(data["channelSlug"], chan);
        assert_eq!(data["channelFolder"], folder);
        assert_eq!(data["channelLabel"], label);
        assert!(data["localDir"].as_str().unwrap().contains("Seaow"));
        assert!(data["localDir"].as_str().unwrap().contains(folder));
        assert!(!data["updatesDir"].as_str().unwrap().is_empty());
        assert!(!data["settingsFile"].as_str().unwrap().is_empty());
    }

    // Sandboxed directory creation enforces 0700 and confinement rejects forbidden names.
    let paths = invoke(
        0,
        "desktop_storage_paths",
        json!({
            "configDir": cfg_dir.to_string_lossy(),
            "localDir": loc_dir.to_string_lossy(),
            "ensureDirs": true
        }),
    );
    assert_eq!(paths["ok"], true);
    let banner = StorageBanner {
        channel: ReleaseChannel::Release,
        config_dir: cfg_dir.clone(),
        local_dir: loc_dir.clone(),
    };
    for forbidden in FORBIDDEN_EXTERNAL_DIRS {
        assert!(!banner.is_confined_path(&loc_dir.join(forbidden)));
    }
    assert!(!banner.is_confined_path(&loc_dir.join("..").join("escape")));

    // Default settings have keepInTray == false and themeMode == "espresso".
    let defaults = invoke(
        0,
        "desktop_settings_load",
        json!({ "configDir": cfg_dir.to_string_lossy() }),
    );
    assert_eq!(defaults["ok"], true);
    assert_eq!(defaults["data"]["keepInTray"], false);
    assert_eq!(defaults["data"]["themeMode"], "espresso");
    assert_eq!(defaults["data"]["updateChannel"], "release");

    // Seed existing settings.json with benign unknown field, legacy closeToTray: true, and secrets.
    fs::write(
        cfg_dir.join("settings.json"),
        serde_json::to_vec_pretty(&json!({
            "themeMode": "daylight",
            "closeToTray": true,
            "customBenignFlag": "preserve_me",
            "apiKey": "leaked-key",
            "cookieHeader": "SAPISID=bad"
        }))
        .unwrap(),
    )
    .unwrap();

    // Load normalizes daylight -> crema, ignores legacy closeToTray, strips secrets, keeps benign extra.
    let loaded = invoke(
        0,
        "desktop_settings_load",
        json!({ "configDir": cfg_dir.to_string_lossy() }),
    );
    assert_eq!(loaded["data"]["themeMode"], "crema");
    assert_eq!(loaded["data"]["keepInTray"], false);
    assert_eq!(loaded["data"]["customBenignFlag"], "preserve_me");
    assert!(loaded["data"].get("apiKey").is_none());
    assert!(loaded["data"].get("cookieHeader").is_none());
    assert!(loaded["data"].get("closeToTray").is_none());

    // Save crema + clamping + secret stripping while preserving benign unknown key on disk.
    let saved = invoke(
        0,
        "desktop_settings_save",
        json!({
            "configDir": cfg_dir.to_string_lossy(),
            "settings": {
                "themeMode": "crema",
                "sidebarWidth": 999,
                "volume": 250,
                "keepInTray": true,
                "updateChannel": "nightly",
                "playlistOrder": ["  PL_B  ", "PL_A", "PL_B", "", "PL_C"],
                "api_secret": "must-strip",
                "password": "nope"
            }
        }),
    );
    assert_eq!(saved["ok"], true);
    assert_eq!(saved["data"]["themeMode"], "crema");
    assert_eq!(saved["data"]["sidebarWidth"], 360);
    assert_eq!(saved["data"]["volume"], 100);
    assert_eq!(saved["data"]["keepInTray"], true);
    assert_eq!(saved["data"]["updateChannel"], "nightly");
    assert_eq!(saved["data"]["playlistOrder"], json!(["PL_B", "PL_A", "PL_C"]));
    assert_eq!(saved["data"]["customBenignFlag"], "preserve_me");

    let sanitized_invalid_channel = invoke(
        0,
        "desktop_settings_save",
        json!({
            "configDir": cfg_dir.to_string_lossy(),
            "settings": { "updateChannel": "invalid_channel" }
        }),
    );
    assert_eq!(sanitized_invalid_channel["data"]["updateChannel"], "release");

    let raw_disk = fs::read_to_string(cfg_dir.join("settings.json")).unwrap();
    let lower = raw_disk.to_ascii_lowercase();
    assert!(!lower.contains("apikey"));
    assert!(!lower.contains("api_secret"));
    assert!(!lower.contains("password"));
    assert!(!lower.contains("cookieheader"));
    assert!(!lower.contains("closetotray"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(cfg_dir.join("settings.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn instance_acquire_contention_wakeup_and_release_work_end_to_end() {
    let _lock = test_singleton_lock();
    let root = temp_dir("instance");
    let loc = root.join("local");
    fs::create_dir_all(&loc).unwrap();

    let first = invoke(
        0,
        "desktop_instance_acquire",
        json!({ "localDir": loc.to_string_lossy(), "patienceMs": 0 }),
    );
    assert_eq!(first["ok"], true);
    assert_eq!(first["data"]["acquired"], true);
    assert_eq!(first["data"]["isPrimary"], true);

    // Second acquisition against the same dir contends on OS lock and writes wakeup.signal.
    let second = invoke(
        0,
        "desktop_instance_acquire",
        json!({ "localDir": loc.to_string_lossy(), "patienceMs": 0 }),
    );
    assert_eq!(second["ok"], true);
    assert_eq!(second["data"]["acquired"], false);
    assert_eq!(second["data"]["isPrimary"], false);
    assert_eq!(second["data"]["wakeupSignaled"], true);

    let poll1 = invoke(
        0,
        "desktop_instance_poll_wakeup",
        json!({ "localDir": loc.to_string_lossy() }),
    );
    assert_eq!(poll1["data"]["wakeup"], true);
    let poll2 = invoke(
        0,
        "desktop_instance_poll_wakeup",
        json!({ "localDir": loc.to_string_lossy() }),
    );
    assert_eq!(poll2["data"]["wakeup"], false);

    // Release unlocks immediately so re-acquire succeeds.
    let rel = invoke(
        0,
        "desktop_instance_release",
        json!({ "localDir": loc.to_string_lossy() }),
    );
    assert_eq!(rel["data"]["released"], true);

    let third = invoke(
        0,
        "desktop_instance_acquire",
        json!({ "localDir": loc.to_string_lossy(), "patienceMs": 0 }),
    );
    assert_eq!(third["data"]["acquired"], true);

    let _ = release_all_instance_guards();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn browser_auth_guards_launch_flags_cancel_slot_and_zero_jargon_errors() {
    let _lock = test_singleton_lock();
    let root = temp_dir("browser_auth");

    // Cleanup removes only auth_ephemeral_* directories.
    let eph = root.join("auth_ephemeral_1_1");
    let covers = root.join("covers");
    fs::create_dir_all(&eph).unwrap();
    fs::create_dir_all(&covers).unwrap();
    fs::write(covers.join("art.jpg"), b"img").unwrap();
    cleanup_ephemeral_auth_dirs(&root);
    assert!(!eph.exists());
    assert!(covers.join("art.jpg").exists());

    // Launch args never include automation/headless flags.
    let args: Vec<String> = build_browser_launch_args(Path::new("/tmp/auth_ephemeral_1"), 49152)
        .into_iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    assert!(args
        .iter()
        .any(|a| a == &format!("--app={GOOGLE_YTM_SIGN_IN_URL}")));
    assert!(!args
        .iter()
        .any(|a| a.contains("enable-automation") || a.contains("headless")));

    // Flatpak Chromium wraps with `flatpak run --filesystem=<profile>:create <app_id>`.
    let fp_chrome = BrowserLaunchTarget {
        protocol: BrowserProtocol::ChromiumCdp,
        display_name: "flatpak:com.google.Chrome".into(),
        executable: PathBuf::from("/usr/bin/flatpak"),
        sandbox: BrowserSandbox::Flatpak {
            flatpak_bin: PathBuf::from("/usr/bin/flatpak"),
            app_id: "com.google.Chrome".into(),
        },
    };
    let (fp_prog, fp_args_os) =
        build_target_command_args(&fp_chrome, Path::new("/tmp/auth_ephemeral_fp"), 49153);
    let fp_args: Vec<String> = fp_args_os
        .into_iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    assert_eq!(fp_prog, PathBuf::from("/usr/bin/flatpak"));
    assert_eq!(fp_args[0], "run");
    assert_eq!(fp_args[1], "--filesystem=/tmp/auth_ephemeral_fp:create");
    assert_eq!(fp_args[2], "com.google.Chrome");
    assert!(fp_args.iter().any(|a| a == "--remote-debugging-port=49153"));

    // Flatpak Firefox (default on Bazzite) launches with `--no-remote --profile` + BiDi port.
    let fp_ff = BrowserLaunchTarget {
        protocol: BrowserProtocol::FirefoxBidi,
        display_name: "flatpak:org.mozilla.firefox".into(),
        executable: PathBuf::from("/usr/bin/flatpak"),
        sandbox: BrowserSandbox::Flatpak {
            flatpak_bin: PathBuf::from("/usr/bin/flatpak"),
            app_id: "org.mozilla.firefox".into(),
        },
    };
    let (_, ff_args_os) =
        build_target_command_args(&fp_ff, Path::new("/tmp/auth_ephemeral_ff"), 49154);
    let ff_args: Vec<String> = ff_args_os
        .into_iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    assert_eq!(ff_args[0], "run");
    assert_eq!(ff_args[1], "--filesystem=/tmp/auth_ephemeral_ff:create");
    assert_eq!(ff_args[2], "org.mozilla.firefox");
    assert!(ff_args.contains(&"--no-remote".to_owned()));
    assert!(ff_args.contains(&"--remote-debugging-port".to_owned()));
    assert!(ff_args.contains(&"49154".to_owned()));
    assert_eq!(
        build_firefox_launch_args(Path::new("/tmp/ff"), 9222).len(),
        7
    );

    // Snap browser detection isolates profiles inside $HOME/snap/<name>/common.
    assert_eq!(
        detect_snap_name_for_path(Path::new("/snap/bin/chromium")).as_deref(),
        Some("chromium")
    );
    assert_eq!(
        detect_snap_name_for_path(Path::new("/snap/bin/firefox")).as_deref(),
        Some("firefox")
    );
    assert_eq!(
        detect_snap_name_for_path(Path::new("/usr/bin/google-chrome")),
        None
    );

    // RAII guard deletes profile dir on drop.
    let prof = create_ephemeral_profile_dir(&root).unwrap();
    fs::write(prof.join("lock"), b"1").unwrap();
    {
        let _guard = EphemeralBrowserGuard::new(prof.clone());
    }
    assert!(!prof.exists());

    // Active cancel slot flips atomically via C-ABI desktop_google_auth_cancel.
    {
        let (flag, _slot) = install_test_cancel_slot_for_test();
        assert!(!flag.load(Ordering::SeqCst));
        let cancelled = invoke(0, "desktop_google_auth_cancel", json!({}));
        assert_eq!(cancelled["ok"], true);
        assert_eq!(cancelled["data"]["cancelled"], true);
        assert!(flag.load(Ordering::SeqCst));
    }

    // desktop_google_auth_start requires valid handle; Cancelled error never maps to download text!
    let no_handle = invoke(0, "desktop_google_auth_start", json!({"lang": "fr"}));
    assert_eq!(no_handle["ok"], false);
    assert_zero_jargon(no_handle["message"].as_str().unwrap());

    let cancel_err = map_browser_auth_err(BrowserAuthError::Cancelled);
    let cancel_fr = crate::ffi::c_api::encode_error_envelope(&cancel_err, "fr");
    let parsed: Value = serde_json::from_str(&cancel_fr).unwrap();
    assert_eq!(parsed["kind"], "InvalidArgument");
    assert!(parsed["message"].as_str().unwrap().contains("connexion"));
    assert!(!parsed["message"]
        .as_str()
        .unwrap()
        .contains("téléchargement"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn media_transport_bind_hwnd_publish_poll_commands_and_stop_match_wire_contract() {
    let _lock = test_singleton_lock();
    assert_eq!(
        OsMediaIdentity::for_channel(ReleaseChannel::Release).mpris_bus_name,
        "org.mpris.MediaPlayer2.SeaowMusic"
    );
    assert!(sanitize_cover_url(Some("https://lh3.googleusercontent.com/art=w544")).is_some());
    assert!(sanitize_cover_url(Some("https://evil.example/a.jpg")).is_none());

    let bound0 = invoke(
        0,
        "desktop_media_bind_hwnd",
        json!({ "hwnd": 0, "forceHeadless": true }),
    );
    assert_eq!(bound0["ok"], true);
    assert_eq!(bound0["data"]["backend"], "inMemory");

    let bound_nz = invoke(
        0,
        "desktop_media_bind_hwnd",
        json!({ "hwnd": 0x0012_3456_i64, "forceHeadless": true }),
    );
    assert_eq!(bound_nz["ok"], true);
    assert_eq!(bound_nz["data"]["hwnd"], 0x0012_3456_i64);
    assert_eq!(
        global_media_bridge().lock().unwrap().bound_hwnd(),
        Some(0x0012_3456)
    );

    let pub_res = invoke(
        0,
        "desktop_media_publish",
        json!({
            "title": "Nuit\n\u{0007}Nocturne",
            "artist": "Nova",
            "album": "Sanctuaire",
            "coverUrl": "https://i.ytimg.com/vi/abc/hqdefault.jpg",
            "positionSecs": 45.0,
            "durationSecs": 180.0,
            "playing": true
        }),
    );
    assert_eq!(pub_res["ok"], true);
    assert_eq!(pub_res["data"]["status"], "playing");
    {
        let guard = global_media_bridge().lock().unwrap();
        assert_eq!(guard.last_metadata().unwrap().title, "Nuit Nocturne");
        assert_eq!(guard.backend_kind(), MediaBackendKind::InMemory);
        for cmd in [
            MediaTransportCommand::Play,
            MediaTransportCommand::Pause,
            MediaTransportCommand::Toggle,
            MediaTransportCommand::Next,
            MediaTransportCommand::Previous,
            MediaTransportCommand::Seek(92.5),
            MediaTransportCommand::Stop,
        ] {
            guard.inject_command(cmd);
        }
    }

    let polled = invoke(0, "desktop_media_poll_commands", json!({}));
    assert_eq!(polled["ok"], true);
    let cmds = polled["data"].as_array().unwrap();
    assert_eq!(cmds.len(), 7);
    assert_eq!(cmds[0], json!({ "command": "play" }));
    assert_eq!(cmds[5], json!({ "command": "seek", "positionSecs": 92.5 }));
    assert_eq!(cmds[6], json!({ "command": "stop" }));

    assert_eq!(
        map_souvlaki_event(&souvlaki::MediaControlEvent::Toggle),
        Some(MediaTransportCommand::Toggle)
    );
    let stopped = invoke(0, "desktop_media_stop", json!({}));
    assert_eq!(stopped["data"]["status"], "stopped");
}

#[test]
fn discord_ipc_framing_unix_socket_and_non_blocking_c_abi_sync() {
    let _lock = test_singleton_lock();
    let payload = br#"{"v":1,"client_id":"1557817028159610880"}"#;
    let frame = encode_ipc_frame(DiscordIpcOpcode::Frame, payload).unwrap();
    let (op, body) = decode_ipc_frame(&mut Cursor::new(frame)).unwrap();
    assert_eq!(op, DiscordIpcOpcode::Frame as u32);
    assert_eq!(body, payload);

    let prefs = DiscordCardPreferences::default();
    let input = DiscordPresenceInput {
        track_id: Some("dQw4w9WgXcQ".into()),
        title: "Track Title".into(),
        artist: "A".into(),
        album: Some("Album".into()),
        cover_url: Some("http://insecure.example/x.png".into()),
        position_secs: 12,
        duration_secs: 200,
        paused: false,
        now_epoch_ms: 1_700_000_000_000,
    };
    let built = build_set_activity_payload(100, "n1", Some(&input), &prefs);
    assert_eq!(built["args"]["activity"]["status_display_type"], 2);
    assert!(built["args"]["activity"]["assets"]["large_image"].is_null());
    assert_eq!(
        built["args"]["activity"]["buttons"][0]["url"],
        "https://music.youtube.com/watch?v=dQw4w9WgXcQ"
    );
    let artist_only_prefs = DiscordCardPreferences {
        show_title: false,
        ..DiscordCardPreferences::default()
    };
    let built_artist = build_set_activity_payload(100, "n2", Some(&input), &artist_only_prefs);
    assert_eq!(built_artist["args"]["activity"]["status_display_type"], 1);
    let app_only_prefs = DiscordCardPreferences {
        show_title: false,
        show_artist: false,
        ..DiscordCardPreferences::default()
    };
    let built_app = build_set_activity_payload(100, "n3", Some(&input), &app_only_prefs);
    assert_eq!(built_app["args"]["activity"]["status_display_type"], 0);

    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        let (client_sock, mut server_sock) = UnixStream::pair().unwrap();
        let mut client = DiscordIpcClient::with_transport(DEFAULT_DISCORD_APP_ID, client_sock);
        client.sync_presence(true, Some(&input), &prefs);
        let (f_op, f_body) = decode_ipc_frame(&mut server_sock).unwrap();
        assert_eq!(f_op, DiscordIpcOpcode::Frame as u32);
        let parsed: Value = serde_json::from_slice(&f_body).unwrap();
        assert_eq!(parsed["cmd"], "SET_ACTIVITY");
        client.disconnect();
        let (c_op, _) = decode_ipc_frame(&mut server_sock).unwrap();
        assert_eq!(c_op, DiscordIpcOpcode::Close as u32);
    }

    // Off-thread C-ABI sync accepts fractional f64 timestamps without blocking.
    let sync = invoke(
        0,
        "desktop_discord_sync",
        json!({
            "enabled": true,
            "card": { "showTitle": true, "showArtist": true },
            "trackId": "dQw4w9WgXcQ",
            "title": "Verre Solaire",
            "artist": "Nova",
            "positionSecs": 12.5,
            "durationSecs": 199.7,
            "paused": false
        }),
    );
    assert_eq!(sync["ok"], true);
    assert_eq!(sync["data"]["queued"], true);
    assert_eq!(
        invoke(0, "desktop_discord_disconnect", json!({}))["ok"],
        true
    );
}

#[test]
fn autostart_generates_isolated_windows_args_and_linux_xdg_files() {
    let _lock = test_singleton_lock();
    let win_exe = Path::new(r"C:\Program Files\Seaow\Music\seaow-music.exe");
    assert_eq!(
        build_autostart_command(win_exe, true),
        r#""C:\Program Files\Seaow\Music\seaow-music.exe" --minimized"#
    );
    let reg_add = build_windows_registry_args(ReleaseChannel::Ptb, Some(win_exe), true, true);
    assert_eq!(reg_add[0], "add");
    assert_eq!(reg_add[3], "com.seaow.music.ptb");

    let root = temp_dir("autostart");
    let enable = invoke(
        0,
        "desktop_autostart_sync",
        json!({
            "enabled": true,
            "channel": "ptb",
            "launchMinimized": true,
            "autostartDir": root.to_string_lossy(),
            "exePath": "/usr/bin/seaow-music"
        }),
    );
    assert_eq!(enable["ok"], true);
    assert_eq!(enable["data"]["enabled"], true);
    assert_eq!(enable["data"]["channel"], "ptb");

    #[cfg(target_os = "linux")]
    {
        let desktop_file = root.join("seaow-music-ptb.desktop");
        assert!(desktop_file.is_file());
        let text = fs::read_to_string(&desktop_file).unwrap();
        assert!(text.contains("--minimized"));
        assert!(!text.to_ascii_lowercase().contains("deno"));
        assert!(!text.to_ascii_lowercase().contains("yt-dlp"));

        let disable = invoke(
            0,
            "desktop_autostart_sync",
            json!({
                "enabled": false,
                "channel": "ptb",
                "autostartDir": root.to_string_lossy()
            }),
        );
        assert_eq!(disable["ok"], true);
        assert!(!desktop_file.exists());
    }

    let dry = invoke(
        0,
        "desktop_autostart_sync",
        json!({ "enabled": true, "headlessDryRun": true }),
    );
    assert_eq!(dry["ok"], true);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cover_url_sanitizers_reject_empty_userinfo_at_and_control_chars() {
    assert!(sanitize_https_cover_url(Some("https://@host.example/img.png")).is_none());
    assert!(sanitize_https_cover_url(Some("https://user@host.example/img.png")).is_none());
    assert!(sanitize_https_cover_url(Some("https://host.example/img\n.png")).is_none());
    assert!(sanitize_https_cover_url(Some("\nhttps://host.example/img.png")).is_none());
    assert!(sanitize_https_cover_url(Some("https://lh3.googleusercontent.com/art@2x.png")).is_some());

    assert!(sanitize_cover_url(Some("https://@host.example/img.png")).is_none());
    assert!(sanitize_cover_url(Some("https://@lh3.googleusercontent.com/art.png")).is_none());
    assert!(sanitize_cover_url(Some("http://@127.0.0.1:41234/cover/abc")).is_none());
    assert!(sanitize_cover_url(Some("https://lh3.googleusercontent.com:443/art.png")).is_none());
    assert!(sanitize_cover_url(Some("https://lh3.googleusercontent.com/art\t.png")).is_none());
    assert!(sanitize_cover_url(Some("https://lh3.googleusercontent.com/art=w544")).is_some());
    assert!(sanitize_cover_url(Some("http://127.0.0.1:41234/cover/abc")).is_some());
}
