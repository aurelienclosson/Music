//! Unit tests for `core/src/ytm`: LRC/LRCLIB 4-tier lyrics cascade, LRU+TTL+account-epoch
//! cache invalidation, `call_once` 0-retry vs transient retry contracts, header verification,
//! playlist dedupe/removal/cover mutations, and fail-closed strict playlist snapshots.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::catalog::model::{Entry, Header, Kind, LyricLine, Lyrics, Page};

use super::browse::{validate_innertube_request, MAX_INNERTUBE_BODY_BYTES};
use super::cache::MAX_CACHE_ENTRIES;
use super::client::{
    locale, page_browse_id, utc_date_compact_from_secs, valid_id, valid_token, YtmAuthHeaders,
    YtmAuthProvider, YtmClient, ORIGIN, WEB_REMIX_CLIENT_NAME_HEADER,
};
use super::library::LikeStatus;
use super::lyrics::{parse_lrc, LyricsTrackMeta};
use super::playlist_loader::{PLAYLIST_MAX_TRACKS, PLAYLIST_TRACKS_MAX_PAGES};
use super::playlists::{
    build_add_playlist_action, build_playlist_update_actions, build_remove_playlist_actions,
    dedupe_batch_video_ids,
};
use super::strict_snapshot::{
    strict_first_playlist, strict_playlist_continuation, strict_snapshot_context,
    StrictPlaylistBatch, StrictPlaylistChain,
};
use super::CancelHandle;

struct MockAuth {
    headers: Mutex<Option<YtmAuthHeaders>>,
    epoch: AtomicU64,
}

impl MockAuth {
    fn signed_in(epoch: u64) -> Arc<Self> {
        Arc::new(Self {
            headers: Mutex::new(Some(YtmAuthHeaders {
                cookie: "SAPISID=testcookie".into(),
                authorization: "SAPISIDHASH 1700000000_deadbeef".into(),
                authuser: "0".into(),
                page_id: Some("1029384756".into()),
            })),
            epoch: AtomicU64::new(epoch),
        })
    }

    fn bump_epoch(&self) -> u64 {
        self.epoch.fetch_add(1, Ordering::AcqRel) + 1
    }
}

impl YtmAuthProvider for MockAuth {
    fn auth_headers(&self) -> Option<YtmAuthHeaders> {
        self.headers.lock().unwrap().clone()
    }

    fn account_epoch(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }
}

struct CapturedRequest {
    path: String,
    headers: String,
    body: String,
}

fn spawn_mock_http<F>(max_requests: usize, handler: F) -> (String, Arc<Mutex<Vec<CapturedRequest>>>)
where
    F: Fn(usize, &str, &str, &str) -> (u16, String) + Send + 'static,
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

            captured_bg.lock().unwrap().push(CapturedRequest {
                path: path.clone(),
                headers: head.clone(),
                body: body.clone(),
            });

            let (status, resp_body) = handler(idx, &path, &head, &body);
            let reason = match status {
                200 => "OK",
                404 => "Not Found",
                500 => "Internal Server Error",
                _ => "Error",
            };
            let reply = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
            let _ = stream.flush();
        }
    });

    (format!("http://{addr}"), captured)
}

#[test]
fn lrc_parser_handles_centiseconds_millis_multi_timestamps_offsets_and_ignores_invalid() {
    let doc = "\
[ar:Daft Punk]
[ti:Instant Crush]
[al:Random Access Memories]
[offset:+500]
[00:12.34] I didn't want to be the one to forget
[00:05.5][01:20.250] Chorus line
[00:08:25] Colon fraction
[02:00] Whole seconds
[105:01.05] Long podcast cue
[00:65.00] Invalid seconds ignored
[xx:yy.zz] Garbage tag ignored
[00:15.00]   
";
    let lines = parse_lrc(doc);
    assert_eq!(lines.len(), 6);
    // All timestamps shifted earlier by offset +500ms and sorted chronologically.
    assert_eq!(lines[0], LyricLine { text: "Chorus line".into(), start_ms: Some(5_000) });
    assert_eq!(lines[1], LyricLine { text: "Colon fraction".into(), start_ms: Some(7_750) });
    assert_eq!(lines[2], LyricLine { text: "I didn't want to be the one to forget".into(), start_ms: Some(11_840) });
    assert_eq!(lines[3], LyricLine { text: "Chorus line".into(), start_ms: Some(79_750) });
    assert_eq!(lines[4], LyricLine { text: "Whole seconds".into(), start_ms: Some(119_500) });
    assert_eq!(lines[5], LyricLine { text: "Long podcast cue".into(), start_ms: Some(6_300_550) });
}

#[tokio::test]
async fn lyrics_four_tier_cascade_covers_cache_ios_lrclib_and_web_fallback() {
    let auth = MockAuth::signed_in(1);

    // Tier 1: Cached offline lyrics bypass all HTTP calls.
    let cached_client = YtmClient::with_endpoints(auth.clone(), "http://127.0.0.1:1", "http://127.0.0.1:1", "http://127.0.0.1:1");
    let cached = Lyrics {
        lines: vec![LyricLine { text: "Offline line".into(), start_ms: Some(1000) }],
        synced: true,
        source: Some("Offline".into()),
    };
    let tier1 = cached_client
        .fetch_lyrics("dQw4w9WgXcQ", "en", None, Some(cached.clone()))
        .await
        .unwrap();
    assert_eq!(tier1, cached);

    // Tier 2: YTM `next` + unauthenticated `IOS_MUSIC` timed karaoke (never sends cookies!).
    let (ytm_base, ytm_reqs) = spawn_mock_http(2, |_idx, path, _hdrs, body| {
        if path.starts_with("/next") {
            (200, json!({
                "contents": {"tab": {"browseId": "MPLYt_timed123"}}
            }).to_string())
        } else if body.contains("IOS_MUSIC") {
            (200, json!({
                "timedLyricsData": [
                    {"lyricLine": "Karaoke cue", "cueRange": {"startTimeMilliseconds": "4200"}}
                ],
                "sourceMessage": "Source: Musixmatch"
            }).to_string())
        } else {
            (500, "{}".into())
        }
    });
    let client_t2 = YtmClient::with_endpoints(auth.clone(), &ytm_base, &ytm_base, "http://127.0.0.1:1");
    let tier2 = client_t2.fetch_lyrics("dQw4w9WgXcQ", "en", None, None).await.unwrap();
    assert!(tier2.synced);
    assert_eq!(tier2.lines[0].start_ms, Some(4200));
    assert_eq!(tier2.source.as_deref(), Some("Source: Musixmatch"));
    {
        let reqs = ytm_reqs.lock().unwrap();
        let ios_hdrs = reqs[1].headers.to_ascii_lowercase();
        assert!(!ios_hdrs.contains("cookie:"), "IOS_MUSIC must NEVER receive session cookies");
        assert!(!ios_hdrs.contains("authorization:"), "IOS_MUSIC must NEVER receive SAPISIDHASH");
    }

    // Tier 3: YTM has no timed lyrics -> LRCLIB returns synced LRC (and receives zero cookies!).
    let (ytm_t3, _) = spawn_mock_http(2, |_idx, path, _hdrs, _body| {
        if path.starts_with("/next") {
            (200, json!({
                "playlistPanelRenderer": {"contents": [{"playlistPanelVideoRenderer": {
                    "videoId": "abc123XYZ00",
                    "title": {"runs": [{"text": "Get Lucky"}]},
                    "longBylineText": {"runs": [{"text": "Daft Punk"}]},
                    "lengthText": {"runs": [{"text": "4:08"}]}
                }}]},
                "tab": {"browseId": "MPLYt_no_timed"}
            }).to_string())
        } else {
            (200, json!({}).to_string())
        }
    });
    let (lrc_t3, lrc_reqs) = spawn_mock_http(1, |_idx, _path, _hdrs, _body| {
        (200, json!({
            "syncedLyrics": "[00:10.50] Like the legend of the phoenix\n[00:14.00] All ends with beginnings",
            "plainLyrics": "Plain fallback",
            "instrumental": false
        }).to_string())
    });
    let client_t3 = YtmClient::with_endpoints(auth.clone(), &ytm_t3, &ytm_t3, &lrc_t3);
    let meta = LyricsTrackMeta {
        album: Some("Random Access Memories".into()),
        ..Default::default()
    };
    let tier3 = client_t3
        .fetch_lyrics("abc123XYZ00", "en", Some(&meta), None)
        .await
        .unwrap();
    assert!(tier3.synced);
    assert_eq!(tier3.source.as_deref(), Some("LRCLIB"));
    assert_eq!(tier3.lines.len(), 2);
    assert_eq!(tier3.lines[0].start_ms, Some(10_500));
    {
        let reqs = lrc_reqs.lock().unwrap();
        let lrc_req = &reqs[0];
        assert!(lrc_req.path.contains("track_name=Get+Lucky") || lrc_req.path.contains("track_name=Get%20Lucky"));
        assert!(lrc_req.path.contains("duration=248"));
        assert!(!lrc_req.headers.to_ascii_lowercase().contains("cookie:"));
    }

    // Tier 4: LRCLIB 404 -> YTM WEB_REMIX plain lyrics fallback.
    let (ytm_t4, _) = spawn_mock_http(3, |_idx, path, _hdrs, body| {
        if path.starts_with("/next") {
            (200, json!({
                "playlistPanelRenderer": {"contents": [{"playlistPanelVideoRenderer": {
                    "videoId": "plainTrack1",
                    "title": {"runs": [{"text": "Rare Song"}]},
                    "longBylineText": {"runs": [{"text": "Indie Band"}]}
                }}]},
                "tab": {"browseId": "MPLYt_plain_only"}
            }).to_string())
        } else if body.contains("IOS_MUSIC") {
            (200, json!({}).to_string())
        } else {
            (200, json!({
                "musicDescriptionShelfRenderer": {
                    "description": {"runs": [{"text": "Plain line one\nPlain line two"}]},
                    "footer": {"runs": [{"text": "Source: LyricFind"}]}
                }
            }).to_string())
        }
    });
    let (lrc_404, _) = spawn_mock_http(1, |_idx, _path, _hdrs, _body| (404, "{}".into()));
    let client_t4 = YtmClient::with_endpoints(auth, &ytm_t4, &ytm_t4, &lrc_404);
    let tier4 = client_t4.fetch_lyrics("plainTrack1", "en", None, None).await.unwrap();
    assert!(!tier4.synced);
    assert_eq!(tier4.lines.len(), 2);
    assert_eq!(tier4.lines[0].text, "Plain line one");
    assert_eq!(tier4.source.as_deref(), Some("Source: LyricFind"));
}

#[tokio::test]
async fn call_once_never_retries_while_call_retries_transient_500_and_sends_required_headers() {
    let auth = MockAuth::signed_in(1);

    // 1. call_once MUST fail after exactly 1 HTTP attempt on HTTP 500 (0 retries).
    let hits_once = Arc::new(AtomicUsize::new(0));
    let hits_once_bg = hits_once.clone();
    let (base_once, reqs_once) = spawn_mock_http(3, move |_idx, _path, _hdrs, _body| {
        hits_once_bg.fetch_add(1, Ordering::SeqCst);
        (500, "{}".into())
    });
    let client_once = YtmClient::with_endpoints(auth.clone(), &base_once, &base_once, &base_once);
    let err = client_once
        .call_once("playlist/create", json!({"title": "No Dupes"}), "en")
        .await
        .unwrap_err();
    assert_eq!(err, "service_unavailable");
    assert_eq!(hits_once.load(Ordering::SeqCst), 1, "call_once must execute strictly 1 attempt");

    let hdrs = reqs_once.lock().unwrap()[0].headers.to_ascii_lowercase();
    assert!(hdrs.contains(&format!("x-origin: {}", ORIGIN.to_ascii_lowercase())));
    assert!(hdrs.contains(&format!("x-youtube-client-name: {WEB_REMIX_CLIENT_NAME_HEADER}")));
    assert!(hdrs.contains("cookie: sapisid=testcookie"));
    assert!(hdrs.contains("authorization: sapisidhash 1700000000_deadbeef"));
    assert!(hdrs.contains("x-goog-authuser: 0"));
    assert!(hdrs.contains("x-goog-pageid: 1029384756"));

    // 2. Standard `call` retries transient HTTP 500 twice and succeeds on attempt 3.
    let hits_retry = Arc::new(AtomicUsize::new(0));
    let hits_retry_bg = hits_retry.clone();
    let (base_retry, _) = spawn_mock_http(3, move |idx, _path, _hdrs, _body| {
        hits_retry_bg.fetch_add(1, Ordering::SeqCst);
        if idx < 2 {
            (500, "{}".into())
        } else {
            (200, json!({"ok": true}).to_string())
        }
    });
    let client_retry = YtmClient::with_endpoints(auth, &base_retry, &base_retry, &base_retry);
    let res = client_retry.call("browse", json!({"browseId": "FEmusic_home"}), "en").await.unwrap();
    assert_eq!(res["ok"], true);
    assert_eq!(hits_retry.load(Ordering::SeqCst), 3);
}

#[test]
fn cache_enforces_ttl_lru_account_epoch_and_snapshot_epoch_guards() {
    let auth = MockAuth::signed_in(10);
    let ytm = YtmClient::new(auth.clone());
    let sample = Page {
        header: Some(Header { title: "Home".into(), ..Default::default() }),
        ..Default::default()
    };

    // TTL expiration.
    ytm.set_cached_page("home:en".into(), sample.clone());
    assert!(ytm.get_cached_page("home:en").is_some());
    {
        let mut state = ytm.page_cache.lock().unwrap();
        state.entries.get_mut("home:en").unwrap().inserted_at =
            Instant::now() - Duration::from_secs(300);
    }
    assert!(ytm.get_cached_page("home:en").is_none());

    // Strict LRU cap at MAX_CACHE_ENTRIES.
    for i in 0..(MAX_CACHE_ENTRIES + 8) {
        ytm.set_cached_page(format!("page:{i}"), Page::default());
    }
    assert_eq!(ytm.page_cache.lock().unwrap().entries.len(), MAX_CACHE_ENTRIES);
    assert!(ytm.get_cached_page("page:0").is_none());
    assert!(ytm.get_cached_page(&format!("page:{}", MAX_CACHE_ENTRIES + 7)).is_some());

    // Account epoch change automatically flushes cache and bumps playlist_snapshot_epoch.
    let epoch_before = ytm.snapshot_epoch();
    auth.bump_epoch();
    assert!(ytm.get_cached_page(&format!("page:{}", MAX_CACHE_ENTRIES + 7)).is_none());
    let epoch_after_switch = ytm.snapshot_epoch();
    assert!(epoch_after_switch > epoch_before);

    // Stale pre-switch epoch cannot write back into fresh cache.
    assert!(!ytm.set_cached_page_if_epoch("page:playlist:PL1:en".into(), sample.clone(), epoch_before));
    assert!(ytm.set_cached_page_if_epoch("page:playlist:PL1:en".into(), sample, epoch_after_switch));

    // Playlist invalidation removes bare + VL + library keys while preserving unrelated entries.
    ytm.set_cached_page("page:playlist:VLPL1:en".into(), Page::default());
    ytm.set_cached_page("browse:library:en".into(), Page::default());
    ytm.set_cached_page("home:fr".into(), Page::default());
    ytm.invalidate_playlist("PL1");
    assert!(ytm.get_cached_page("page:playlist:PL1:en").is_none());
    assert!(ytm.get_cached_page("page:playlist:VLPL1:en").is_none());
    assert!(ytm.get_cached_page("browse:library:en").is_none());
    assert!(ytm.get_cached_page("home:fr").is_some());
}

#[test]
fn playlist_edit_dedupe_counterpart_removal_and_update_validation_rules() {
    // Default add omits dedupeOption; allow_duplicate opts into DEDUPE_OPTION_SKIP.
    let unique = build_add_playlist_action("dQw4w9WgXcQ", false);
    assert_eq!(unique["action"], "ACTION_ADD_VIDEO");
    assert_eq!(unique["addedVideoId"], "dQw4w9WgXcQ");
    assert!(unique.get("dedupeOption").is_none());

    let allow_dup = build_add_playlist_action("dQw4w9WgXcQ", true);
    assert_eq!(allow_dup["dedupeOption"], "DEDUPE_OPTION_SKIP");

    let existing: HashSet<String> = ["in_list".to_owned()].into_iter().collect();
    let batch = dedupe_batch_video_ids(
        vec!["a1".into(), "in_list".into(), "a1".into(), "bad id".into(), "b2".into()],
        &existing,
    );
    assert_eq!(batch, vec!["a1".to_owned(), "b2".to_owned()]);

    // Counterpart + duplicate removal prefers ACTION_REMOVE_VIDEO with setVideoId.
    let entries = vec![
        Entry { id: "trackA".into(), kind: Kind::Track, set_video_id: Some("SET_1".into()), ..Default::default() },
        Entry { id: "trackA".into(), kind: Kind::Track, set_video_id: Some("SET_2".into()), ..Default::default() },
        Entry { id: "trackA_omv".into(), kind: Kind::Track, set_video_id: Some("SET_3".into()), ..Default::default() },
    ];
    let actions = build_remove_playlist_actions(&entries, "trackA", Some("trackA_omv"), Some("SET_1"));
    assert_eq!(actions.len(), 3);
    assert_eq!(actions[0]["action"], "ACTION_REMOVE_VIDEO");
    assert_eq!(actions[2]["removedVideoId"], "trackA_omv");

    let fallback = build_remove_playlist_actions(&[], "trackB", Some("trackB_omv"), None);
    assert_eq!(fallback.len(), 2);
    assert_eq!(fallback[0]["action"], "ACTION_REMOVE_VIDEO_BY_VIDEO_ID");
    assert_eq!(fallback[1]["removedVideoId"], "trackB_omv");

    // Update actions validation.
    let upd = build_playlist_update_actions("PLabc123", Some("  Chill  "), Some("Desc")).unwrap();
    assert_eq!(upd.len(), 2);
    for bad in ["", "LM", "SE", "RDCLAK5uy_x", "MPSPshow", "../bad"] {
        assert_eq!(build_playlist_update_actions(bad, Some("T"), None), Err("invalid id".into()));
    }
}

#[tokio::test]
async fn playlist_set_cover_uploads_blob_and_removes_thumbnail() {
    let auth = MockAuth::signed_in(1);
    let (base, reqs) = spawn_mock_http(3, |_idx, path, _hdrs, _body| {
        if path.contains("playlist_custom_thumbnail") {
            (200, json!({"encryptedBlobId": "BLOB_XYZ_99"}).to_string())
        } else {
            (200, json!({"status": "STATUS_SUCCEEDED"}).to_string())
        }
    });
    let ytm = YtmClient::with_endpoints(auth, &base, &base, &base);
    // Tiny valid base64 payload (`data:image/jpeg;base64,...`).
    ytm.playlist_set_cover("VLPLmy123", Some("data:image/jpeg;base64,/9j/4AAQ"), "en")
        .await
        .unwrap();
    ytm.playlist_set_cover("PLmy123", None, "en").await.unwrap();

    let captured = reqs.lock().unwrap();
    assert_eq!(captured.len(), 3);
    assert!(captured[0].path.contains("playlist_custom_thumbnail"));
    assert!(captured[1].body.contains("ACTION_SET_CUSTOM_THUMBNAIL"));
    assert!(captured[1].body.contains("BLOB_XYZ_99"));
    assert!(captured[2].body.contains("ACTION_REMOVE_CUSTOM_THUMBNAIL"));
}

#[test]
fn ids_tokens_locales_dates_endpoints_and_locks_enforce_invariants() {
    assert_eq!(utc_date_compact_from_secs(0), "19700101");
    assert_eq!(utc_date_compact_from_secs(1_709_164_800), "20240229");
    assert_eq!(utc_date_compact_from_secs(1_797_720_000), "20261219");

    assert_eq!(locale("fr"), ("fr", "FR"));
    assert_eq!(locale("en"), ("en", "US"));
    assert_eq!(locale("de"), ("en", "US"));
    assert_eq!(LikeStatus::Like.endpoint(), "like/like");
    assert_eq!(LikeStatus::RemoveLike.endpoint(), "like/removelike");
    assert_eq!(LikeStatus::Dislike.endpoint(), "like/dislike");

    assert!(valid_id("MPREb_123-abc") && !valid_id("../evil"));
    assert!(valid_token("4qmFsgI9%3D%3D") && !valid_token("a&b"));
    assert_eq!(page_browse_id("profile", "UCabcdefghijklmnopqrstuv").unwrap(), "UCabcdefghijklmnopqrstuv");
    assert!(page_browse_id("profile", "UCshort").is_err());

    assert!(validate_innertube_request("browse/edit_playlist", &json!({"playlistId": "PL1"})).is_ok());
    assert!(validate_innertube_request("account/delete", &json!({})).is_err());
    let huge = json!({"x": "a".repeat(MAX_INNERTUBE_BODY_BYTES + 16)});
    assert!(validate_innertube_request("browse", &huge).is_err());

    let ytm = YtmClient::anonymous();
    let (h1, g1) = ytm.register_cancel(&["playlist:PL99".into()]);
    let (h2, g2) = ytm.register_cancel(&["playlist:PL99".into()]);
    assert!(h1.is_cancelled() && !h2.is_cancelled());
    drop(g1);
    assert!(ytm.cancel("VLPL99"));
    assert!(h2.is_cancelled());
    drop(g2);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let a = ytm.playlist_lock("PL55").await;
        let b = ytm.playlist_lock("VLPL55").await;
        assert!(Arc::ptr_eq(&a, &b));
        let fa = ytm.playlist_fetch_lock("PL55").await;
        let fb = ytm.playlist_fetch_lock("VLPL55").await;
        assert!(Arc::ptr_eq(&fa, &fb));
    });
}

#[test]
fn strict_snapshot_enforces_complete_chains_and_fail_closed_guards() {
    let track = |id: &str| -> Value {
        json!({"musicResponsiveListItemRenderer": {
            "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{
                "text": "Song", "navigationEndpoint": {"watchEndpoint": {"videoId": id}}
            }]}}}]
        }})
    };
    let first = json!({
        "header": {"musicDetailHeaderRenderer": {"title": {"runs": [{"text": "My Mix"}]}}},
        "contents": {"twoColumnBrowseResultsRenderer": {
            "secondaryContents": {"sectionListRenderer": {"contents": [{"musicPlaylistShelfRenderer": {
                "playlistId": "PLsample",
                "contents": [
                    track("song1"),
                    {"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": "NEXT_1"}}}}
                ]
            }}]}}
        }}
    });
    let (page, initial) = strict_first_playlist(&first, "PLsample").unwrap();
    assert_eq!(page.header.unwrap().title, "My Mix");
    let mut chain = StrictPlaylistChain::default();
    chain.append(initial).unwrap();
    let cont = json!({"continuationContents": {"musicPlaylistShelfContinuation": {"contents": [track("song1")]}}});
    chain.append(strict_playlist_continuation(&cont, "PLsample").unwrap()).unwrap();
    let tracks = chain.finish(Some(2)).unwrap();
    assert_eq!(tracks.len(), 2);

    // Rejects cyclic tokens, limits, signed-out context, and account/epoch drift.
    let mut cyc = StrictPlaylistChain::default();
    cyc.append(StrictPlaylistBatch { tracks: vec![], next: Some("A".into()) }).unwrap();
    assert!(cyc.append(StrictPlaylistBatch { tracks: vec![], next: Some("A".into()) }).is_err());

    assert!(strict_snapshot_context(true, 1, 1, 4, 4, false).is_ok());
    assert_eq!(strict_snapshot_context(false, 1, 1, 4, 4, false).unwrap_err(), "auth_changed");
    assert_eq!(strict_snapshot_context(true, 1, 2, 4, 4, false).unwrap_err(), "auth_changed");
    assert_eq!(strict_snapshot_context(true, 1, 1, 4, 5, false).unwrap_err(), "playlist_snapshot_changed");
    assert_eq!(strict_snapshot_context(true, 1, 1, 4, 4, true).unwrap_err(), "aborted");

    const {
        assert!(PLAYLIST_MAX_TRACKS == 10_000);
        assert!(PLAYLIST_TRACKS_MAX_PAGES == 250);
    }
    let ch = CancelHandle::new();
    assert!(!ch.is_cancelled());
    ch.cancel();
    assert!(ch.is_cancelled());
}

#[tokio::test]
async fn authoritative_video_clip_id_resolves_omv_and_counterpart_without_fuzzy_search_on_atv() {
    let auth = MockAuth::signed_in(1);
    let (base, reqs) = spawn_mock_http(3, |_idx, _path, _hdrs, body| {
        if body.contains("\"atvWithClip\"") {
            (
                200,
                json!({
                    "playlistPanelRenderer": {
                        "contents": [{
                            "playlistPanelVideoWrapperRenderer": {
                                "primaryRenderer": {
                                    "playlistPanelVideoRenderer": {
                                        "videoId": "atvWithClip",
                                        "navigationEndpoint": {
                                            "watchEndpoint": {
                                                "watchEndpointMusicSupportedConfigs": {
                                                    "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" }
                                                }
                                            }
                                        }
                                    }
                                },
                                "counterpart": [{
                                    "counterpartRenderer": {
                                        "playlistPanelVideoRenderer": { "videoId": "omvCounterpart1" }
                                    }
                                }]
                            }
                        }]
                    }
                })
                .to_string(),
            )
        } else if body.contains("\"omvDirect\"") {
            (
                200,
                json!({
                    "playlistPanelRenderer": {
                        "contents": [{
                            "playlistPanelVideoRenderer": {
                                "videoId": "omvDirect",
                                "navigationEndpoint": {
                                    "watchEndpoint": {
                                        "watchEndpointMusicSupportedConfigs": {
                                            "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_OMV" }
                                        }
                                    }
                                }
                            }
                        }]
                    }
                })
                .to_string(),
            )
        } else {
            (
                200,
                json!({
                    "playlistPanelRenderer": {
                        "contents": [{
                            "playlistPanelVideoRenderer": {
                                "videoId": "atvAudioOnly",
                                "navigationEndpoint": {
                                    "watchEndpoint": {
                                        "watchEndpointMusicSupportedConfigs": {
                                            "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" }
                                        }
                                    }
                                }
                            }
                        }]
                    }
                })
                .to_string(),
            )
        }
    });
    let ytm = YtmClient::with_endpoints(auth, &base, &base, &base);
    assert_eq!(
        ytm.authoritative_video_clip_id("atvWithClip").await.unwrap(),
        Some("omvCounterpart1".into())
    );
    assert_eq!(
        ytm.authoritative_video_clip_id("omvDirect").await.unwrap(),
        Some("omvDirect".into())
    );
    assert_eq!(
        ytm.authoritative_video_clip_id("atvAudioOnly").await.unwrap(),
        None
    );
    // Cached repeat lookup performs zero extra HTTP calls and never invokes /search.
    assert_eq!(
        ytm.authoritative_video_clip_id("atvAudioOnly").await.unwrap(),
        None
    );
    let captured = reqs.lock().unwrap();
    assert_eq!(captured.len(), 3);
    assert!(captured.iter().all(|r| !r.path.contains("search")));
}
