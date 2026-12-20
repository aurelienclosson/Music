//! Comprehensive unit tests exercising every UniFFI export in [`crate::ffi`] against real
//! `seaowcore` domain data (10-band EQ DSP, InnerTube catalog JSON parsing, `.seao` v2 AEAD
//! encryption & 64 KiB range decryption, `Seaow/Music` storage paths, Seaow Connect protocol
//! framing, and Last.fm RFC 1321 signing).

use std::{collections::HashMap, fs, path::PathBuf};

use serde_json::json;

use super::*;

#[test]
fn core_version_matches_cargo_package() {
    assert_eq!(ffi_core_version(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn audio_dsp_eq_presets_clamping_filter_chain_and_bitrate_ceilings() {
    let freqs = ffi_eq_band_frequencies();
    assert_eq!(freqs, vec![31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]);
    assert_eq!(ffi_eq_max_gain_db(), 12.0);

    let presets = ffi_eq_presets();
    assert_eq!(presets.len(), 4);
    assert_eq!(presets[0].name, "flat");
    assert_eq!(presets[1].gains_db, ffi_eq_preset_gains(FfiEqPresetId::Bass));
    assert_eq!(presets[3].gains_db, vec![-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0, -1.0]);

    let clamped = ffi_clamp_eq_bands(vec![18.5, -25.0, f64::NAN, 3.25]);
    assert_eq!(clamped.len(), 10);
    assert_eq!((clamped[0].center_hz, clamped[0].gain_db, clamped[0].millibels), (31, 12.0, 1200));
    assert_eq!((clamped[1].center_hz, clamped[1].gain_db, clamped[1].millibels), (62, -12.0, -1200));
    assert_eq!((clamped[2].center_hz, clamped[2].gain_db, clamped[2].millibels), (125, 0.0, 0));
    assert_eq!((clamped[3].center_hz, clamped[3].gain_db, clamped[3].millibels), (250, 3.25, 325));
    assert_eq!(clamped[9].gain_db, 0.0);

    let dirty = FfiAudioSettings {
        bands_db: vec![99.0; 10],
        crossfade: true,
        crossfade_seconds: 99,
        quality: FfiStreamQuality::Normal,
        normalize: true,
    };
    let clean = ffi_sanitize_audio_settings(dirty.clone());
    assert_eq!(clean.bands_db, vec![12.0; 10]);
    assert_eq!(clean.crossfade_seconds, 12);
    assert_eq!(clean.quality, FfiStreamQuality::Normal);

    let chain = ffi_audio_filter_chain(dirty);
    assert!(chain.contains("equalizer=f=31:t=o:w=1:g=12.0"));
    assert!(chain.contains("alimiter=limit=0.95:level=0"));
    assert!(chain.contains("loudnorm=I=-14:TP=-1.5:LRA=11:linear=true"));

    assert_eq!(ffi_stream_bitrate_ceiling(FfiStreamQuality::Low), Some(80_000));
    assert_eq!(ffi_stream_bitrate_ceiling(FfiStreamQuality::Normal), Some(160_000));
    assert_eq!(ffi_stream_bitrate_ceiling(FfiStreamQuality::High), None);
}

#[test]
fn audio_dsp_loudness_normalization_and_equal_power_crossfade_preserve_headroom() {
    let flat_off = ffi_calculate_loudness_gain(Some(-9.0), Some(-0.2), vec![0.0; 10], false);
    assert_eq!(flat_off.gain_db, 0.0);
    assert!((flat_off.linear_gain - 1.0).abs() < 1e-9);
    assert!(!flat_off.limiter_active);

    let loud_track = ffi_calculate_loudness_gain(Some(-8.0), Some(-0.1), vec![0.0; 10], true);
    assert_eq!(loud_track.target_lufs, -14.0);
    assert!((loud_track.gain_db - (-6.0)).abs() < 1e-9);
    assert!(loud_track.linear_gain < 1.0);
    assert!(loud_track.limiter_active);

    // Quiet track with high true peak (-0.5 dBTP) and +4 dB bass boost must cap gain to avoid clipping
    let peak_capped = ffi_calculate_loudness_gain(
        Some(-22.0),
        Some(-0.5),
        ffi_eq_preset_gains(FfiEqPresetId::Bass),
        true,
    );
    assert!(peak_capped.gain_db <= -1.5 - (-0.5) - 6.0 + 1e-9);

    // Untagged live stream fallback uses +3.5 dB makeup gain when flat
    let untagged = ffi_calculate_loudness_gain(None, None, vec![0.0; 10], true);
    assert!((untagged.gain_db - 3.5).abs() < 1e-9);
    assert!((untagged.linear_gain - 1.496235656).abs() < 1e-4);

    // Equal-power crossfade maintains constant unity power (cos^2 + sin^2 == 1.0)
    let curve = ffi_equal_power_crossfade_curve(6, 25);
    assert_eq!(curve.len(), 25);
    assert!((curve[0].fade_out_gain - 1.0).abs() < 1e-9);
    assert!(curve[0].fade_in_gain.abs() < 1e-9);
    assert!(curve[24].fade_out_gain.abs() < 1e-9);
    assert!((curve[24].fade_in_gain - 1.0).abs() < 1e-9);
    for pt in &curve {
        let power = pt.fade_out_gain * pt.fade_out_gain + pt.fade_in_gain * pt.fade_in_gain;
        assert!((power - 1.0).abs() < 1e-9, "non-unity crossfade power: {power}");
    }
    let midpoint = ffi_equal_power_crossfade(3.0, 6);
    assert!((midpoint.fade_out_gain - midpoint.fade_in_gain).abs() < 1e-9);
}

#[test]
fn catalog_parsers_cover_home_explore_playlist_album_artist_search_and_lyrics() {
    let browse_fixture = json!({
        "contents": {
            "twoColumnBrowseResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [
                                    {
                                        "musicResponsiveHeaderRenderer": {
                                            "title": { "runs": [{ "text": "Discovery" }] },
                                            "subtitle": { "runs": [{ "text": "Album • 2001" }] },
                                            "straplineTextOne": {
                                                "runs": [{
                                                    "text": "Daft Punk",
                                                    "navigationEndpoint": {
                                                        "browseEndpoint": {
                                                            "browseId": "UC_daft",
                                                            "browseEndpointContextSupportedConfigs": {
                                                                "browseEndpointContextMusicConfig": {
                                                                    "pageType": "MUSIC_PAGE_TYPE_ARTIST"
                                                                }
                                                            }
                                                        }
                                                    }
                                                }]
                                            },
                                            "secondSubtitle": { "runs": [{ "text": "14 songs" }] }
                                        }
                                    },
                                    {
                                        "musicShelfRenderer": {
                                            "contents": [{
                                                "musicResponsiveListItemRenderer": {
                                                    "flexColumns": [
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": {
                                                                    "runs": [{
                                                                        "text": "One More Time",
                                                                        "navigationEndpoint": {
                                                                            "watchEndpoint": { "videoId": "FGBhQbmPwH8" }
                                                                        }
                                                                    }]
                                                                }
                                                            }
                                                        },
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": { "runs": [{ "text": "5:20" }] }
                                                            }
                                                        }
                                                    ]
                                                }
                                            }]
                                        }
                                    },
                                    {
                                        "musicCarouselShelfRenderer": {
                                            "header": {
                                                "musicCarouselShelfBasicHeaderRenderer": {
                                                    "title": { "runs": [{ "text": "Quick picks" }] }
                                                }
                                            },
                                            "contents": [{
                                                "musicTwoRowItemRenderer": {
                                                    "title": { "runs": [{ "text": "Homework" }] },
                                                    "subtitle": { "runs": [{ "text": "1997" }] },
                                                    "navigationEndpoint": {
                                                        "browseEndpoint": {
                                                            "browseId": "MPREb_homework",
                                                            "browseEndpointContextSupportedConfigs": {
                                                                "browseEndpointContextMusicConfig": {
                                                                    "pageType": "MUSIC_PAGE_TYPE_ALBUM"
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }]
                                        }
                                    }
                                ]
                            }
                        }
                    }
                }]
            }
        }
    })
    .to_string();

    let home_shelves = ffi_parse_home_json(browse_fixture.clone()).unwrap();
    assert_eq!(home_shelves.len(), 2);
    assert_eq!(home_shelves[0].items[0].id, "FGBhQbmPwH8");
    assert_eq!(home_shelves[0].items[0].kind, FfiItemKind::Track);
    assert!(!home_shelves[0].items[0].has_video_clip);
    assert_eq!(home_shelves[1].title, "Quick picks");
    assert_eq!(home_shelves[1].items[0].kind, FfiItemKind::Album);

    let album = ffi_parse_album_json(browse_fixture.clone()).unwrap();
    assert_eq!(album.header.as_ref().unwrap().title, "Discovery");
    assert_eq!(album.header.as_ref().unwrap().artist, "Daft Punk");
    assert_eq!(album.tracks.len(), 1);
    assert_eq!(album.tracks[0].duration_seconds, 320);

    assert_eq!(ffi_parse_playlist_json(browse_fixture.clone()).unwrap().tracks.len(), 1);
    assert_eq!(ffi_parse_artist_json(browse_fixture.clone()).unwrap().shelves.len(), 1);
    assert_eq!(ffi_parse_explore_json(browse_fixture).unwrap().shelves[0].title, "Quick picks");

    let search_json = json!({
        "contents": {
            "musicResponsiveListItemRenderer": {
                "flexColumns": [
                    {
                        "musicResponsiveListItemFlexColumnRenderer": {
                            "text": {
                                "runs": [{
                                    "text": "Digital Love",
                                    "navigationEndpoint": { "watchEndpoint": { "videoId": "4whD6uAryMs" } }
                                }]
                            }
                        }
                    },
                    {
                        "musicResponsiveListItemFlexColumnRenderer": {
                            "text": { "runs": [{ "text": "4:58" }] }
                        }
                    }
                ]
            }
        }
    })
    .to_string();
    let search_res = ffi_parse_search_json(search_json).unwrap();
    assert_eq!(search_res.items.len(), 1);
    assert_eq!(search_res.items[0].id, "4whD6uAryMs");

    let suggestions_json = json!({
        "contents": [
            { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "daft punk" }] } } },
            { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "daft punk discovery" }] } } }
        ]
    })
    .to_string();
    assert_eq!(
        ffi_parse_suggestions_json(suggestions_json).unwrap(),
        vec!["daft punk", "daft punk discovery"]
    );

    let timed_lyrics_json = json!({
        "timedLyricsData": [
            { "lyricLine": "One more time", "cueRange": { "startTimeMilliseconds": "12500" } },
            { "lyricLine": "We're gonna celebrate", "cueRange": { "startTimeMilliseconds": "16200" } }
        ],
        "sourceMessage": "Source: LyricFind"
    })
    .to_string();
    let lyrics = ffi_parse_lyrics_json(timed_lyrics_json).unwrap();
    assert!(lyrics.synced);
    assert_eq!(lyrics.lines.len(), 2);
    assert_eq!(lyrics.lines[0].start_ms, Some(12_500));
    assert_eq!(lyrics.source.as_deref(), Some("Source: LyricFind"));

    assert!(matches!(
        ffi_parse_home_json("{not valid json".into()),
        Err(FfiError::InvalidJson { .. })
    ));
}

#[test]
fn offline_seao_v2_roundtrip_64kib_range_decrypt_http_ranges_and_media_allowlists() {
    let master_key = ffi_derive_account_master_key(
        "acct_seaow_user_01".into(),
        vec![0x5A; 32],
    )
    .unwrap();
    assert_eq!(master_key.len(), 32);

    let derived = ffi_derive_seao_key(master_key.clone(), vec![0x11; 32]).unwrap();
    assert_eq!(derived.file_key.len(), 32);
    assert_eq!(derived.header_key.len(), 32);
    assert_eq!(derived.nonce_prefix.len(), 4);
    assert!(matches!(
        ffi_derive_seao_key(vec![1, 2, 3], vec![0x11; 32]),
        Err(FfiError::InvalidArgument { .. })
    ));

    let dir = std::env::temp_dir().join(format!("seaow-ffi-seao-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file_path = dir.join("track_01.seao");
    let path_str = file_path.to_string_lossy().into_owned();

    // 160 KiB payload spanning 3 ChaCha20-Poly1305 64 KiB AEAD chunks
    let plaintext: Vec<u8> = (0..163_840).map(|i| ((i * 37 + 13) % 253) as u8).collect();
    let info = ffi_encrypt_seao_v2(
        path_str.clone(),
        master_key.clone(),
        plaintext.clone(),
        "audio/webm; codecs=opus".into(),
    )
    .unwrap();
    assert_eq!(info.payload_len, 163_840);
    assert_eq!(info.chunk_size, 65_536);
    assert_eq!(info.mime_type, "audio/webm");

    let inspected = ffi_inspect_seao_v2(path_str.clone(), master_key.clone()).unwrap();
    assert_eq!(inspected, info);

    // Decrypt across both 64 KiB chunk boundaries (65500..=131120)
    let slice = ffi_decrypt_seao_v2_range(path_str.clone(), master_key.clone(), 65_500, 131_120).unwrap();
    assert_eq!(slice.start, 65_500);
    assert_eq!(slice.end, 131_120);
    assert_eq!(slice.payload_len, 163_840);
    assert_eq!(slice.bytes.as_slice(), &plaintext[65_500..=131_120]);

    // Wrong account key fails with Crypto error
    let wrong_key = vec![0xEE; 32];
    assert!(matches!(
        ffi_decrypt_seao_v2_range(path_str.clone(), wrong_key, 0, 1024),
        Err(FfiError::Crypto { .. })
    ));

    // Out-of-bounds range fails with RangeNotSatisfiable
    assert!(matches!(
        ffi_decrypt_seao_v2_range(path_str, master_key, 200_000, 210_000),
        Err(FfiError::RangeNotSatisfiable { .. })
    ));

    let _ = fs::remove_dir_all(&dir);

    // HTTP Range header parsing
    let full = ffi_parse_http_byte_range(None, 100_000).unwrap();
    assert!(!full.is_partial);
    assert_eq!((full.start, full.end, full.length), (0, 99_999, 100_000));

    let partial = ffi_parse_http_byte_range(Some("bytes=65536-131071".into()), 200_000).unwrap();
    assert!(partial.is_partial);
    assert_eq!((partial.start, partial.end, partial.length), (65_536, 131_071, 65_536));

    assert!(matches!(
        ffi_parse_http_byte_range(Some("bytes=5000-".into()), 1000),
        Err(FfiError::RangeNotSatisfiable { .. })
    ));

    // SSRF-safe media URL allowlists & cover normalization
    assert!(ffi_is_allowed_media_url(
        "https://rr2---sn-4g5edn6y.googlevideo.com/videoplayback?id=1".into(),
        FfiMediaUrlKind::Stream
    ));
    assert!(!ffi_is_allowed_media_url(
        "https://127.0.0.1:8080/videoplayback".into(),
        FfiMediaUrlKind::AnyMedia
    ));
    let cover = ffi_normalize_cover_url("https://lh3.googleusercontent.com/cover123=w120-h120".into());
    assert_eq!(cover.fetch_url, "https://lh3.googleusercontent.com/cover123=w544-h544-l90-rj");
    assert_eq!(cover.hash.len(), 24);
}

#[test]
fn platform_storage_paths_connect_framing_and_lastfm_rfc1321_signatures() {
    let layout = ffi_resolve_android_storage_paths(
        "/data/user/0/com.seaow.music/files".into(),
        "/data/user/0/com.seaow.music/cache".into(),
        Some("/storage/emulated/0/Android/data/com.seaow.music/files".into()),
    )
    .unwrap();
    assert_eq!(
        PathBuf::from(&layout.app_root),
        PathBuf::from("/data/user/0/com.seaow.music/files").join("Seaow").join("Music")
    );
    assert_eq!(
        PathBuf::from(&layout.offline_dir),
        PathBuf::from("/data/user/0/com.seaow.music/files")
            .join("Seaow")
            .join("Music")
            .join("offline")
    );
    assert_eq!(
        PathBuf::from(&layout.updates_cache_dir),
        PathBuf::from("/data/user/0/com.seaow.music/cache")
            .join("Seaow")
            .join("Music")
            .join("updates")
    );
    assert!(layout.pictures_dir.unwrap().ends_with("Pictures"));

    assert_eq!(ffi_resolve_channel_folder("com.seaow.music.ptb".into()), "Music PTB");
    assert!(matches!(
        ffi_resolve_seaow_subpath("/tmp".into(), "com.seaow.music".into(), Some("../etc/passwd".into())),
        Err(FfiError::InvalidArgument { .. })
    ));

    // Seaow Connect pair code & JSON round-trips
    assert_eq!(
        ffi_extract_connect_pair_code("seaow://connect/pair?code=a7b-9k2".into()),
        Some("A7B9K2".into())
    );
    let snap = FfiConnectPlaybackSnapshot {
        track_id: Some("FGBhQbmPwH8".into()),
        title: "One More Time".into(),
        artist: "Daft Punk".into(),
        album: "Discovery".into(),
        cover: Some("https://lh3.googleusercontent.com/cover".into()),
        playing: true,
        position_seconds: 42.5,
        duration_seconds: 320.0,
        volume_percent: 100,
        shuffle_mode: "smart".into(),
        repeat_mode: "all".into(),
        output_name: "Sony WH-1000XM5".into(),
        queue: vec![FfiConnectTrack {
            id: "FGBhQbmPwH8".into(),
            title: "One More Time".into(),
            artist: "Daft Punk".into(),
            album: "Discovery".into(),
            cover: Some("https://lh3.googleusercontent.com/cover".into()),
            duration_seconds: 320,
            hue: 180,
        }],
        queue_index: 0,
        priority_count: 0,
        updated_at_ms: 1_760_000_000_000,
    };
    let snap_json = ffi_serialize_connect_snapshot_json(snap.clone()).unwrap();
    let parsed_snap = ffi_parse_connect_snapshot_json(snap_json).unwrap();
    assert_eq!(parsed_snap, snap);

    let cmd = FfiConnectCommandEnvelope {
        target_device_id: "dev_android_01".into(),
        command: "transfer".into(),
        seek_seconds: None,
        volume_percent: None,
        shuffle_mode: Some("off".into()),
        repeat_mode: Some("one".into()),
        tracks: snap.queue,
        queue_index: Some(0),
        track_id: Some("FGBhQbmPwH8".into()),
        playing: Some(true),
        position_seconds: Some(42.5),
    };
    let cmd_json = ffi_serialize_connect_command_json(cmd.clone()).unwrap();
    let parsed_cmd = ffi_parse_connect_command_json(cmd_json).unwrap();
    assert_eq!(parsed_cmd, cmd);

    assert!(matches!(
        ffi_serialize_connect_command_json(FfiConnectCommandEnvelope {
            command: "exec_shell".into(),
            ..cmd
        }),
        Err(FfiError::InvalidArgument { .. })
    ));

    // Last.fm signature & method allowlist verification
    // Standard Last.fm sig vector: api_key="key123", artist="Daft Punk", method="track.updateNowPlaying",
    // sk="sess456", track="One More Time", secret="sec789"
    // Concatenated string: "api_keykey123artistDaft Punkmethodtrack.updateNowPlayingsksess456trackOne More Timesec789"
    let mut params = HashMap::new();
    params.insert("method".into(), "track.updateNowPlaying".into());
    params.insert("api_key".into(), "key123".into());
    params.insert("artist".into(), "Daft Punk".into());
    params.insert("track".into(), "One More Time".into());
    params.insert("sk".into(), "sess456".into());
    params.insert("format".into(), "json".into());

    ffi_lastfm_validate_params(params.clone()).unwrap();
    let sig = ffi_lastfm_sign_params(params.clone(), "sec789".into()).unwrap();
    assert_eq!(sig.len(), 32);
    assert_eq!(sig, "ab18e28790ad34dd96aabadf07a842a4");

    let signed_form = ffi_lastfm_build_signed_form(params, "sec789".into()).unwrap();
    assert_eq!(signed_form.get("api_sig").map(String::as_str), Some(sig.as_str()));
    assert_eq!(signed_form.get("format").map(String::as_str), Some("json"));

    let mut utf8_scrobble = HashMap::new();
    utf8_scrobble.insert("method".into(), "track.scrobble".into());
    utf8_scrobble.insert("api_key".into(), "key123".into());
    utf8_scrobble.insert("artist".into(), "Aurélien".into());
    utf8_scrobble.insert("track".into(), "Nocturne".into());
    utf8_scrobble.insert("sk".into(), "sess456".into());
    utf8_scrobble.insert("timestamp".into(), "1760000000".into());
    assert_eq!(
        ffi_lastfm_sign_params(utf8_scrobble, "sec789".into()).unwrap(),
        "20d5ea60a1ee4c1b9629c22cf030a826"
    );

    let mut forbidden = HashMap::new();
    forbidden.insert("method".into(), "user.getInfo".into());
    assert!(matches!(
        ffi_lastfm_validate_params(forbidden),
        Err(FfiError::InvalidArgument { .. })
    ));
}

#[test]
fn ffi_together_e2e_connect_sanitization_and_account_guard_roundtrip() {
    assert_eq!(
        ffi_connect_sanitize_device_name("  \x07Pixel 9 Pro\n ".into()),
        "Pixel 9 Pro"
    );

    let generated_code = ffi_together_generate_short_code().unwrap();
    let derived_gen = ffi_together_derive_short_code(generated_code.clone(), None, false).unwrap();
    assert_eq!(derived_gen.canonical_code, generated_code);

    let derived = ffi_together_derive_short_code("bn2g xfrun".into(), None, false).unwrap();
    assert_eq!(derived.canonical_code, "BN2G-XFRUN");
    assert!(matches!(
        ffi_together_derive_short_code("bn2g xfruk".into(), None, false),
        Err(FfiError::InvalidArgument { .. })
    ));
    let hkdf_key = ffi_together_derive_hkdf_key(
        derived.room_key_base64url.clone(),
        derived.room_id.clone(),
    )
    .unwrap();
    assert_eq!(hkdf_key.len(), 43);

    let leader = FfiTogetherRoomSession::new(
        derived.room_id.clone(),
        hkdf_key.clone(),
        "leader_01".into(),
        FfiTogetherSenderRole::Leader,
    )
    .unwrap();
    let peer = FfiTogetherRoomSession::new(
        derived.room_id,
        hkdf_key,
        "peer_02".into(),
        FfiTogetherSenderRole::Peer,
    )
    .unwrap();

    let wire = leader.seal_wire_frame(b"sync-payload".to_vec()).unwrap();
    assert_eq!(leader.outgoing_seq(), 1);
    assert_eq!(peer.open_wire_frame(wire.clone()).unwrap(), b"sync-payload");
    // Replay of identical wire frame must fail with FfiError::Crypto
    assert!(matches!(peer.open_wire_frame(wire), Err(FfiError::Crypto { .. })));

    let track_frame = leader
        .seal_message_json(
            json!({
                "t": "track",
                "track": { "id": "FGBhQbmPwH8", "title": "One More Time", "artist": "Daft Punk", "duration": 320.0 },
                "playing": true,
                "position": 15.0
            })
            .to_string(),
        )
        .unwrap();
    let opened_json = peer.open_message_json(track_frame).unwrap();
    assert!(opened_json.contains("\"t\":\"track\""));
    assert!(peer.snapshot_json().unwrap().contains("\"FGBhQbmPwH8\""));

    let guard = FfiAccountSessionGuard::in_memory();
    assert_eq!(guard.session_epoch(), 0);
    let menu_a = json!({
        "activeAccountHeaderRenderer": {
            "accountName": { "runs": [{ "text": "Alice" }] },
            "channelId": "UCalice01234567890123456"
        },
        "paid": "https://www.youtube.com/paid_memberships"
    })
    .to_string();
    let commit_a = guard
        .commit_verified_account_menu("SAPISID=sap_a".into(), "0".into(), None, 1, menu_a.clone())
        .unwrap();
    assert_eq!(commit_a.session_epoch, 1);
    assert!(!commit_a.purge_offline_vault);

    // Same-account refresh keeps epoch=1 and purge_offline_vault=false
    let refresh_a = guard
        .commit_verified_account_menu("SAPISID=sap_a2".into(), "0".into(), None, 1, menu_a)
        .unwrap();
    assert_eq!(refresh_a.session_epoch, 1);
    assert!(!refresh_a.purge_offline_vault);

    // Sign-out increments epoch and signals offline vault purge
    let out = guard.sign_out().unwrap();
    assert_eq!(out.session_epoch, 2);
    assert!(out.purge_offline_vault);
    assert!(guard.active_account_id().is_none());
}
