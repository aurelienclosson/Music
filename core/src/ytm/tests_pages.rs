//! Unit tests for `page_browse_id` VL normalization, `/next` (`playlistPanelRenderer`) fallbacks,
//! empty-page cache avoidance, and `page_unavailable` error signaling.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::client::{
    is_playlist_backed_id, page_browse_id, strip_vl_prefix, AnonymousAuthProvider, YtmClient,
};

struct CapturedReq {
    path: String,
    body: String,
}

fn spawn_mock_ytm<F>(max_requests: usize, handler: F) -> (String, Arc<Mutex<Vec<CapturedReq>>>)
where
    F: Fn(usize, &str, &str) -> (u16, String) + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_bg = captured.clone();

    std::thread::spawn(move || {
        for (idx, stream) in listener.incoming().take(max_requests).enumerate() {
            let Ok(mut stream) = stream else { break };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let mut header_end = None;
            let mut content_len = 0usize;
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                        content_len = hdr_str
                            .lines()
                            .find_map(|l| {
                                let lower = l.to_ascii_lowercase();
                                lower.strip_prefix("content-length:")?.trim().parse().ok()
                            })
                            .unwrap_or(0);
                    }
                }
                if let Some(end) = header_end {
                    if raw.len() >= end + content_len {
                        break;
                    }
                }
            }
            let split = header_end.unwrap_or(raw.len());
            let head = String::from_utf8_lossy(&raw[..split]).into_owned();
            let body = String::from_utf8_lossy(&raw[split..]).into_owned();
            let path = head
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/")
                .to_owned();
            captured_bg.lock().unwrap().push(CapturedReq {
                path: path.clone(),
                body: body.clone(),
            });
            let (status, resp_body) = handler(idx, &path, &body);
            let reason = if status == 200 { "OK" } else { "Error" };
            let reply = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });

    (format!("http://{addr}"), captured)
}

fn mock_panel_response() -> Value {
    json!({
        "contents": {
            "singleColumnMusicWatchNextResultsRenderer": {
                "tabbedRenderer": {
                    "watchNextTabbedResultsRenderer": {
                        "tabs": [{
                            "tabRenderer": {
                                "content": {
                                    "musicQueueRenderer": {
                                        "content": {
                                            "playlistPanelRenderer": {
                                                "title": {"runs": [{"text": "Radio\u{00A0}Mix"}]},
                                                "contents": [
                                                    {
                                                        "playlistPanelVideoRenderer": {
                                                            "videoId": "dQw4w9WgXcQ",
                                                            "title": {"runs": [{"text": "Track One"}]},
                                                            "shortBylineText": {"runs": [{"text": "Artist\u{202F}A"}]},
                                                            "lengthText": {"runs": [{"text": "3:33"}]},
                                                            "thumbnail": {"thumbnails": [{"url": "https://img/1", "width": 544}]}
                                                        }
                                                    },
                                                    {
                                                        "playlistPanelVideoWrapperRenderer": {
                                                            "primaryRenderer": {
                                                                "playlistPanelVideoRenderer": {
                                                                    "videoId": "abc123def45",
                                                                    "title": {"runs": [{"text": "Track Two"}]},
                                                                    "shortBylineText": {"runs": [{"text": "Artist B"}]},
                                                                    "lengthText": {"runs": [{"text": "4:05"}]},
                                                                    "navigationEndpoint": {"watchEndpoint": {"videoId": "abc123def45", "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_ATV"}}}}
                                                                }
                                                            },
                                                            "counterpart": [{
                                                                "counterpartRenderer": {
                                                                    "playlistPanelVideoRenderer": {
                                                                        "videoId": "clip9876543"
                                                                    }
                                                                }
                                                            }]
                                                        }
                                                    }
                                                ]
                                            }
                                        }
                                    }
                                }
                            }
                        }]
                    }
                }
            }
        }
    })
}

#[test]
fn page_browse_id_normalizes_vl_and_preserves_direct_browse_ids() {
    assert_eq!(strip_vl_prefix("VLVLPL123"), "PL123");
    assert_eq!(strip_vl_prefix("VLVLOLAK5uy_1"), "OLAK5uy_1");
    assert_eq!(strip_vl_prefix("VLMPSP123"), "MPSP123");
    assert!(is_playlist_backed_id("PL123"));
    assert!(is_playlist_backed_id("OLAK5uy_abc"));
    assert!(is_playlist_backed_id("RDAMVM123"));
    assert!(is_playlist_backed_id("LM"));
    assert!(is_playlist_backed_id("SE"));
    assert!(is_playlist_backed_id("WL"));
    assert!(is_playlist_backed_id("UU123"));
    assert!(is_playlist_backed_id("LL123"));
    assert!(!is_playlist_backed_id("MPREb_123"));

    // Playlist-backed IDs receive exactly one VL prefix across album/playlist/podcast.
    for kind in ["album", "playlist", "podcast"] {
        assert_eq!(page_browse_id(kind, "VLVLPL123").unwrap(), "VLPL123");
        assert_eq!(
            page_browse_id(kind, "VLVLOLAK5uy_1").unwrap(),
            "VLOLAK5uy_1"
        );
        assert_eq!(
            page_browse_id(kind, "RDAMVMdQw4w9WgXcQ").unwrap(),
            "VLRDAMVMdQw4w9WgXcQ"
        );
        assert_eq!(page_browse_id(kind, "LM").unwrap(), "VLLM");
        assert_eq!(page_browse_id(kind, "SE").unwrap(), "VLSE");
        assert_eq!(page_browse_id(kind, "UUabc").unwrap(), "VLUUabc");
        assert_eq!(page_browse_id(kind, "LLabc").unwrap(), "VLLLabc");
        assert_eq!(page_browse_id(kind, "WL").unwrap(), "VLWL");

        // Direct browse IDs NEVER receive a VL prefix.
        assert_eq!(page_browse_id(kind, "MPREb_xyz").unwrap(), "MPREb_xyz");
        assert_eq!(page_browse_id(kind, "VLMPSP123").unwrap(), "MPSP123");
        assert_eq!(page_browse_id(kind, "MPSP123").unwrap(), "MPSP123");
        assert_eq!(
            page_browse_id(kind, "FEmusic_home").unwrap(),
            "FEmusic_home"
        );
        assert_eq!(
            page_browse_id(kind, "UCabcdefghijklmnopqrstuv").unwrap(),
            "UCabcdefghijklmnopqrstuv"
        );
    }

    assert_eq!(
        page_browse_id("profile", "UCabcdefghijklmnopqrstuv").unwrap(),
        "UCabcdefghijklmnopqrstuv"
    );
    assert!(page_browse_id("profile", "UCshort").is_err());
    assert!(page_browse_id("playlist", "VLVL").is_err());
}

#[tokio::test]
async fn page_falls_back_to_next_panel_when_browse_returns_empty_or_noindex_microformat() {
    let (base, captured) = spawn_mock_ytm(2, |_idx, path, _body| {
        if path.starts_with("/browse") {
            (
                200,
                json!({
                    "responseContext": {},
                    "microformat": {"microformatDataRenderer": {"noindex": true}}
                })
                .to_string(),
            )
        } else {
            (200, mock_panel_response().to_string())
        }
    });

    let ytm = YtmClient::with_endpoints(Arc::new(AnonymousAuthProvider), &base, &base, &base);
    let page = ytm
        .page("playlist", "VLVLRDAMVMdQw4w9WgXcQ", "fr")
        .await
        .expect("next fallback should succeed");

    assert_eq!(page.tracks.len(), 2);
    assert_eq!(page.tracks[0].artist, "Artist A");
    assert!(page.tracks[1].has_video_clip);
    assert_eq!(page.header.as_ref().unwrap().title, "Radio Mix");
    assert!(page.continuation.is_none());

    let reqs = captured.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(reqs[0].path.starts_with("/browse"));
    assert!(reqs[1].path.starts_with("/next"));
    let browse_body: Value = serde_json::from_str(&reqs[0].body).unwrap();
    let next_body: Value = serde_json::from_str(&reqs[1].body).unwrap();
    assert_eq!(browse_body["browseId"], "VLRDAMVMdQw4w9WgXcQ");
    assert_eq!(next_body["playlistId"], "RDAMVMdQw4w9WgXcQ");
    assert_eq!(next_body["isAudioOnly"], true);
    assert!(ytm
        .get_cached_page("page:playlist:RDAMVMdQw4w9WgXcQ:fr")
        .is_some());
}

#[tokio::test]
async fn page_merges_microformat_header_with_next_tracks_when_browse_omits_shelf() {
    let (base, _captured) = spawn_mock_ytm(2, |_idx, path, _body| {
        if path.starts_with("/browse") {
            (
                200,
                json!({
                    "microformat": {
                        "microformatDataRenderer": {
                            "title": "Top Mix - YouTube Music",
                            "description": "Curated\u{00A0}Selection"
                        }
                    }
                })
                .to_string(),
            )
        } else {
            (200, mock_panel_response().to_string())
        }
    });

    let ytm = YtmClient::with_endpoints(Arc::new(AnonymousAuthProvider), &base, &base, &base);
    let page = ytm
        .page("playlist", "PLTopMix12345", "en")
        .await
        .expect("merged header + next tracks");

    assert_eq!(page.header.as_ref().unwrap().title, "Top Mix");
    assert_eq!(page.header.as_ref().unwrap().description, "Curated Selection");
    assert_eq!(page.tracks.len(), 2);
}

#[tokio::test]
async fn page_refuses_to_cache_empty_page_and_returns_page_unavailable() {
    let (base, _captured) = spawn_mock_ytm(2, |_idx, _path, _body| {
        (
            200,
            json!({
                "responseContext": {},
                "microformat": {"microformatDataRenderer": {"noindex": true}}
            })
            .to_string(),
        )
    });

    let ytm = YtmClient::with_endpoints(Arc::new(AnonymousAuthProvider), &base, &base, &base);
    let err = ytm
        .page("playlist", "PLCsHQTaZQCjA", "fr")
        .await
        .unwrap_err();
    assert_eq!(err, "page_unavailable");
    assert!(ytm
        .get_cached_page("page:playlist:PLCsHQTaZQCjA:fr")
        .is_none());
}

#[tokio::test]
async fn page_allows_legitimately_empty_user_playlist_with_real_header() {
    let (base, captured) = spawn_mock_ytm(1, |_idx, _path, _body| {
        (
            200,
            json!({
                "header": {
                    "musicEditablePlaylistDetailHeaderRenderer": {
                        "header": {
                            "musicResponsiveHeaderRenderer": {
                                "title": {"runs": [{"text": "New List"}]}
                            }
                        }
                    }
                },
                "contents": {
                    "twoColumnBrowseResultsRenderer": {
                        "secondaryContents": {
                            "sectionListRenderer": {
                                "contents": [{
                                    "musicPlaylistShelfRenderer": { "contents": [] }
                                }]
                            }
                        }
                    }
                }
            })
            .to_string(),
        )
    });

    let ytm = YtmClient::with_endpoints(Arc::new(AnonymousAuthProvider), &base, &base, &base);
    let page = ytm
        .page("playlist", "PLnewEmptyList", "en")
        .await
        .expect("empty user playlist with real header must succeed");

    assert_eq!(page.header.as_ref().unwrap().title, "New List");
    assert!(page.tracks.is_empty());
    assert_eq!(
        captured.lock().unwrap().len(),
        1,
        "must not invoke /next when browse returned a real playlist shelf and header"
    );
}

#[tokio::test]
async fn playlist_tracks_strips_repeated_vl_falls_back_to_next_and_never_caches_empty() {
    let (base, _captured) = spawn_mock_ytm(4, |_idx, path, body| {
        if body.contains("PLemptyDead") {
            return (
                200,
                json!({"microformat": {"microformatDataRenderer": {"noindex": true}}}).to_string(),
            );
        }
        if path.starts_with("/browse") {
            (
                200,
                json!({"microformat": {"microformatDataRenderer": {"noindex": true}}}).to_string(),
            )
        } else {
            (200, mock_panel_response().to_string())
        }
    });

    let ytm = YtmClient::with_endpoints(Arc::new(AnonymousAuthProvider), &base, &base, &base);
    let tracks = ytm
        .playlist_tracks("VLVLRDAMVM1", "en", None)
        .await
        .expect("playlist_tracks fallback succeeds");
    assert_eq!(tracks.len(), 2);

    let empty = ytm
        .playlist_tracks("PLemptyDead", "en", None)
        .await
        .expect("empty playlist_tracks returns empty vec");
    assert!(empty.is_empty());
    assert!(ytm
        .get_cached_page("page:playlist:PLemptyDead:en")
        .is_none());
}

#[tokio::test]
async fn playlist_tracks_then_page_on_microformat_only_and_suggestions_shelf_uses_next_without_cache_poison() {
    // 1. Microformat-only /browse (no shelf) -> playlist_tracks calls /next, preserves header,
    //    and subsequent page() receives BOTH the preserved microformat header AND the /next tracks.
    let (base, captured) = spawn_mock_ytm(2, |_idx, path, _body| {
        if path.starts_with("/browse") {
            (
                200,
                json!({
                    "microformat": {
                        "microformatDataRenderer": {
                            "title": "Top Mix - YouTube Music",
                            "description": "Curated\u{00A0}Selection"
                        }
                    }
                })
                .to_string(),
            )
        } else {
            (200, mock_panel_response().to_string())
        }
    });

    let ytm = YtmClient::with_endpoints(Arc::new(AnonymousAuthProvider), &base, &base, &base);
    let tracks = ytm
        .playlist_tracks("PLMicroOnly123", "en", None)
        .await
        .expect("playlist_tracks should fall back to /next");
    assert_eq!(tracks.len(), 2);
    assert_eq!(captured.lock().unwrap().len(), 2);

    // Subsequent page() hits the complete cached entry (header preserved + 2 tracks, no extra HTTP).
    let page = ytm
        .page("playlist", "PLMicroOnly123", "en")
        .await
        .expect("page should return cached complete page");
    assert_eq!(page.header.as_ref().unwrap().title, "Top Mix");
    assert_eq!(page.header.as_ref().unwrap().description, "Curated Selection");
    assert_eq!(page.tracks.len(), 2);

    // 2. Microformat header + Suggestions-only shelf -> has_real_browse_shelf is false -> /next!
    let (sug_base, sug_reqs) = spawn_mock_ytm(2, |_idx, path, _body| {
        if path.starts_with("/browse") {
            (
                200,
                json!({
                    "microformat": {
                        "microformatDataRenderer": {
                            "title": "Chill Mix - YouTube Music"
                        }
                    },
                    "contents": {
                        "twoColumnBrowseResultsRenderer": {
                            "secondaryContents": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicShelfRenderer": {
                                            "title": {"runs": [{"text": "Suggestions"}]},
                                            "contents": []
                                        }
                                    }]
                                }
                            }
                        }
                    }
                })
                .to_string(),
            )
        } else {
            (200, mock_panel_response().to_string())
        }
    });
    let sug_ytm =
        YtmClient::with_endpoints(Arc::new(AnonymousAuthProvider), &sug_base, &sug_base, &sug_base);
    let sug_page = sug_ytm
        .page("playlist", "PLSugOnly123", "en")
        .await
        .expect("suggestions-only shelf must trigger /next");
    assert_eq!(sug_page.header.as_ref().unwrap().title, "Chill Mix");
    assert_eq!(sug_page.tracks.len(), 2);
    assert_eq!(sug_reqs.lock().unwrap().len(), 2);

    // 3. Microformat-only /browse where /next returns empty MUST NOT poison page_cache.
    let (fail_base, _) = spawn_mock_ytm(2, |_idx, path, _body| {
        if path.starts_with("/browse") {
            (
                200,
                json!({
                    "microformat": {
                        "microformatDataRenderer": {
                            "title": "Ghost Mix - YouTube Music"
                        }
                    }
                })
                .to_string(),
            )
        } else {
            (200, json!({}).to_string())
        }
    });
    let fail_ytm = YtmClient::with_endpoints(
        Arc::new(AnonymousAuthProvider),
        &fail_base,
        &fail_base,
        &fail_base,
    );
    let empty_tracks = fail_ytm
        .playlist_tracks("PLMicroEmptyNext", "en", None)
        .await
        .expect("returns empty vec when /next empty");
    assert!(empty_tracks.is_empty());
    assert!(
        fail_ytm
            .get_cached_page("page:playlist:PLMicroEmptyNext:en")
            .is_none(),
        "0-track microformat-only page must never poison page_cache"
    );
}

#[test]
fn lrclib_parsers_strip_bom_and_sanitize_unicode_spaces() {
    use super::lyrics::{parse_lrc, parse_plain_lyrics};

    let lrc = "\u{FEFF}[00:01.00]Line\u{00A0}One\n[00:02.00]Line\u{202F}Two\u{200B}";
    let parsed_lrc = parse_lrc(lrc);
    assert_eq!(parsed_lrc.len(), 2);
    assert_eq!(parsed_lrc[0].text, "Line One");
    assert_eq!(parsed_lrc[0].start_ms, Some(1000));
    assert_eq!(parsed_lrc[1].text, "Line Two");
    assert_eq!(parsed_lrc[1].start_ms, Some(2000));

    let plain = "\u{FEFF}1\u{202F}2\u{00A0}3\u{2009}4\u{200A}5\u{2007}6\u{2008}7\u{200B}";
    let parsed_plain = parse_plain_lyrics(plain);
    assert_eq!(parsed_plain.len(), 1);
    assert_eq!(parsed_plain[0].text, "1 2 3 4 5 6 7");
    assert_eq!(parsed_plain[0].start_ms, None);
}
