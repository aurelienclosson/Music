//! Unit and ignored live-network tests for `ytm` client transport, LRU page cache, cancellation
//! registry, playlist locks, epoch guards, and removal action builders.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::auth::Auth;

use super::cache::MAX_CACHE_ENTRIES;
use super::client::{locale, page_browse_id, valid_id, valid_token, API};
use super::model::{self, Entry, Kind, Page};
use super::parse;
use super::playlists::build_remove_playlist_actions;
use super::{CancelHandle, Ytm, PLAYLIST_MAX_TRACKS, PLAYLIST_TRACKS_MAX_PAGES};

#[test]
fn profile_browse_uses_a_valid_channel_id_without_a_playlist_prefix() {
    let channel = "UCabcdefghijklmnopqrstuv";
    assert_eq!(page_browse_id("profile", channel).unwrap(), channel);
    for invalid in ["", "UCshort", "PLabcdefghijklmnopqrstuv", "UCabcdefghijklmnopqrstu/", "UCabcdefghijklmnopqrstuvw"] {
        assert!(page_browse_id("profile", invalid).is_err(), "{invalid}");
    }
    assert_eq!(page_browse_id("playlist", "PLsample").unwrap(), "VLPLsample");
    assert_eq!(page_browse_id("podcast", "MPSPsample").unwrap(), "MPSPsample");
}

#[test]
fn ids_and_tokens_are_checked() {
    assert!(valid_id("MPREb_K8qWMWVqXGi") && valid_id("PLabc-123"));
    assert!(!valid_id("") && !valid_id("a/b") && !valid_id("a b") && !valid_id("a?b=c"));
    assert!(valid_token("4qmFsgI9%3D%3D") && !valid_token("a&b") && !valid_token(""));
}

#[test]
fn language_maps_to_a_region() {
    assert_eq!(locale("fr"), ("fr", "FR"));
    assert_eq!(locale("en"), ("en", "US"));
    assert_eq!(locale("xx"), ("en", "US"));
}

#[test]
fn cache_stores_and_expires_pages() {
    let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-cache-test")));
    let sample_page = Page {
        header: Some(model::Header {
            title: "Test Page".into(),
            ..Default::default()
        }),
        ..Default::default()
    };

    assert!(ytm.get_cached_page("test:key").is_none());
    ytm.set_cached_page("test:key".into(), sample_page.clone());

    let retrieved = ytm.get_cached_page("test:key");
    assert!(retrieved.is_some());
    assert_eq!(retrieved.unwrap().header.unwrap().title, "Test Page");

    // Manually simulate expired entry past PAGE_CACHE_TTL
    if let Ok(mut cache) = ytm.page_cache.lock() {
        if let Some(entry) = cache.get_mut("test:key") {
            entry.inserted_at = Instant::now() - Duration::from_secs(300);
        }
    }

    assert!(ytm.get_cached_page("test:key").is_none());

    // Test explicit cache clearing
    ytm.set_cached_page("test:key2".into(), sample_page.clone());
    assert!(ytm.get_cached_page("test:key2").is_some());
    ytm.clear_page_cache();
    assert!(ytm.get_cached_page("test:key2").is_none());
}

#[test]
fn cache_lru_eviction_bounds_entries() {
    let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-cache-lru-test")));
    let sample_page = Page::default();

    for i in 0..(MAX_CACHE_ENTRIES + 10) {
        ytm.set_cached_page(format!("page:{i}"), sample_page.clone());
    }

    let count = ytm.page_cache.lock().unwrap().len();
    assert_eq!(count, MAX_CACHE_ENTRIES);
    // Earliest entries should have been evicted by LRU
    assert!(ytm.get_cached_page("page:0").is_none());
    assert!(ytm.get_cached_page("page:1").is_none());
    // Most recent entries should be present
    assert!(ytm.get_cached_page(&format!("page:{}", MAX_CACHE_ENTRIES + 9)).is_some());
}

#[test]
fn playlist_invalidation_clears_playlist_and_library() {
    let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-cache-inval-test")));
    let page = Page::default();

    ytm.set_cached_page("page:playlist:PL123:en".into(), page.clone());
    ytm.set_cached_page("page:playlist:VLPL123:en".into(), page.clone());
    ytm.set_cached_page("browse:library:en".into(), page.clone());
    ytm.set_cached_page("browse:library_playlists:en".into(), page.clone());
    ytm.set_cached_page("home:en".into(), page.clone());
    ytm.set_cached_page("page:playlist:PL456:en".into(), page.clone());

    ytm.invalidate_playlist("PL123");

    assert!(ytm.get_cached_page("page:playlist:PL123:en").is_none());
    assert!(ytm.get_cached_page("page:playlist:VLPL123:en").is_none());
    assert!(ytm.get_cached_page("browse:library:en").is_none());
    assert!(ytm.get_cached_page("browse:library_playlists:en").is_none());
    // Other pages should stay intact
    assert!(ytm.get_cached_page("home:en").is_some());
    assert!(ytm.get_cached_page("page:playlist:PL456:en").is_some());
}

#[test]
fn library_invalidation_clears_library_only() {
    let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-cache-lib-test")));
    let page = Page::default();

    ytm.set_cached_page("browse:library:en".into(), page.clone());
    ytm.set_cached_page("browse:library_playlists:en".into(), page.clone());
    ytm.set_cached_page("browse:explore:en".into(), page.clone());
    ytm.set_cached_page("home:en".into(), page.clone());

    ytm.invalidate_library_cache();

    assert!(ytm.get_cached_page("browse:library:en").is_none());
    assert!(ytm.get_cached_page("browse:library_playlists:en").is_none());
    assert!(ytm.get_cached_page("browse:explore:en").is_some());
    assert!(ytm.get_cached_page("home:en").is_some());
}

#[test]
fn continuation_body_is_valid_json() {
    let auth = Auth::new(std::env::temp_dir().join("seaow-test-cb"));
    let ytm = Ytm::new(auth);
    let bytes = ytm.continuation_body("en");
    let val: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(val["context"]["client"]["clientName"], "WEB_REMIX");
    assert_eq!(val["context"]["client"]["hl"], "en");
    assert_eq!(val["context"]["client"]["gl"], "US");
}

#[test]
fn cancel_handle_signals_cancellation() {
    let handle = CancelHandle::new();
    assert!(!handle.is_cancelled());
    handle.cancel();
    assert!(handle.is_cancelled());
}

#[test]
fn cancel_registry_deduplicates_and_cleans_up() {
    let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-cancel-test")));
    let (h1, g1) = ytm.register_cancel(&["playlist:PL100".to_string(), "req_1".to_string()]);
    assert!(!h1.is_cancelled());

    // Re-registering the same key cancels the older handle
    let (h2, g2) = ytm.register_cancel(&["playlist:PL100".to_string(), "req_2".to_string()]);
    assert!(h1.is_cancelled());
    assert!(!h2.is_cancelled());

    drop(g1);
    // h2 should still be registered and not cancelled
    assert!(!h2.is_cancelled());

    // Cancel by key cancels h2
    assert!(ytm.cancel("req_2"));
    assert!(h2.is_cancelled());

    drop(g2);
    // Registry map is cleaned up
    assert!(!ytm.cancel("req_2"));
}

#[test]
fn cancel_by_playlist_key_matches_variants() {
    let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-cancel-pl-test")));
    let (h, _guard) = ytm.register_cancel(&["playlist:PL999".to_string()]);
    assert!(!h.is_cancelled());

    // Cancelling by bare ID or VL-prefixed ID should match playlist:PL999
    assert!(ytm.cancel("VLPL999"));
    assert!(h.is_cancelled());
}

#[test]
fn playlist_tracks_limits_are_sufficient_for_10k_tracks() {
    const {
        assert!(PLAYLIST_MAX_TRACKS == 10_000);
        assert!(PLAYLIST_TRACKS_MAX_PAGES >= 200);
        // With 50 tracks/page average, 250 pages yields 12,500 tracks, comfortably > 10,000
        assert!(PLAYLIST_TRACKS_MAX_PAGES * 50 >= PLAYLIST_MAX_TRACKS);
    }
}

/// Against the real service. Run by hand: `cargo test -p seaow-music --lib live -- --ignored --nocapture`.
#[test]
#[ignore = "uses the network"]
fn live_pages_parse() {
    tauri::async_runtime::block_on(async {
        let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-live-test")));
        let search = parse::search(&ytm.call("search", json!({"query": "daft punk"}), "fr").await.unwrap());
        println!("search: top={:?} entries={}", search.top.as_ref().map(|t| (&t.title, t.kind)), search.entries.len());
        for e in search.entries.iter().take(12) {
            println!("  {:?} {} | {} | artist={} album={} dur={} cover={}", e.kind, e.id, e.title, e.artist, e.album, e.duration, e.cover.is_some());
        }
        assert!(search.top.is_some() && search.entries.len() > 10);

        let first = |kind: model::Kind| {
            if let Some(top) = &search.top {
                if top.kind == kind {
                    return Some(top.id.clone());
                }
            }
            search.entries.iter().find(|e| e.kind == kind).map(|e| e.id.clone())
        };
        for (kind, id) in [("album", first(model::Kind::Album)), ("artist", first(model::Kind::Artist)), ("playlist", first(model::Kind::Playlist))] {
            let Some(id) = id else { continue };
            let browse_id = if kind == "playlist" { format!("VL{id}") } else { id.clone() };
            let page = parse::page(&ytm.call("browse", json!({"browseId": browse_id}), "fr").await.unwrap());
            println!("{kind} {id}: header={:?} tracks={} shelves={:?} continuation={}", page.header.as_ref().map(|h| (&h.title, &h.artist, &h.stats)), page.tracks.len(), page.shelves.iter().map(|s| (&s.title, s.entries.len())).collect::<Vec<_>>(), page.continuation.is_some());
            if let Some(token) = &page.continuation {
                println!("  continuation token: {token}");
                let next_url = format!("{API}/browse?ctoken={token}&continuation={token}&type=next&prettyPrint=false");
                let res = ytm.post(next_url, json!({}), "fr").await;
                match res {
                    Ok(val) => {
                        let p = parse::page(&val);
                        println!("  continuation parsed: tracks={} shelves={} next_continuation={:?}", p.tracks.len(), p.shelves.len(), p.continuation.is_some());
                        if let Some(first_track) = p.tracks.first() {
                            println!("    first continuation track: {} by {}", first_track.title, first_track.artist);
                        }
                    }
                    Err(e) => println!("  continuation error: {e}"),
                }
            }
            if let Some(t) = page.tracks.first() {
                println!("  first: {} | {} | {}s | cover={}", t.title, t.artist, t.duration, t.cover.is_some());
            }
        }

        // Verify large playlist continuation across multiple turns (e.g. 756 tracks)
        let xfm_id = "VLPLAD02s1mkiiWBlYS5RqFV7xI3q3Enha-L";
        let xfm_data = ytm.call("browse", json!({"browseId": xfm_id}), "fr").await.unwrap();
        let mut xfm_page = parse::page(&xfm_data);
        assert_eq!(xfm_page.tracks.len(), 100);
        assert!(xfm_page.continuation.is_some());
        let mut total_loaded = xfm_page.tracks.len();
        while let Some(token) = xfm_page.continuation.take() {
            let next_url = format!("{API}/browse?ctoken={token}&continuation={token}&type=next&prettyPrint=false");
            let resp = ytm.post(next_url, json!({}), "fr").await.unwrap();
            xfm_page = parse::page(&resp);
            total_loaded += xfm_page.tracks.len();
        }
        assert_eq!(total_loaded, 756);

        let home = parse::page(&ytm.call("browse", json!({"browseId": "FEmusic_home"}), "fr").await.unwrap());
        println!("home: shelves={:?} continuation={}", home.shelves.iter().map(|s| (&s.title, s.entries.len())).collect::<Vec<_>>(), home.continuation.is_some());
        assert!(!home.shelves.is_empty());

        for (section, id) in [("explore", "FEmusic_explore"), ("new", "FEmusic_new_releases_albums"), ("charts", "FEmusic_charts")] {
            let page = parse::page(&ytm.call("browse", json!({"browseId": id}), "fr").await.unwrap());
            println!("{section}: shelves={:?} continuation={}", page.shelves.iter().map(|s| (&s.title, s.entries.len())).collect::<Vec<_>>(), page.continuation.is_some());
            assert!(!page.shelves.is_empty(), "{section} is empty");
        }
        let suggestions = parse::suggestions(&ytm.call("music/get_search_suggestions", json!({"input": "daft"}), "fr").await.unwrap());
        println!("suggestions: {suggestions:?}");
        assert!(!suggestions.is_empty());
    });
}

#[test]
#[ignore = "uses the network"]
fn live_podcasts_work() {
    tauri::async_runtime::block_on(async {
        let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-live-test")));
        let pod_page = ytm.browse("podcasts", "fr").await.unwrap();
        println!(
            "browse('podcasts'): shelves={:?} continuation={}",
            pod_page.shelves.iter().map(|s| (&s.title, s.entries.len())).collect::<Vec<_>>(),
            pod_page.continuation.is_some()
        );
        assert!(pod_page.shelves.len() >= 2, "expected shows shelf + themed episode shelves");
        assert_eq!(pod_page.shelves[0].title, "Podcasts");
        assert!(pod_page.shelves[0].entries.iter().all(|e| e.kind == Kind::Podcast && e.id.starts_with("MPSP")));

        let ep_shelf = &pod_page.shelves[1];
        assert!(!ep_shelf.entries.is_empty());
        assert!(ep_shelf.entries.iter().any(|e| e.kind == Kind::Episode && e.duration > 0));

        let show_id = pod_page.shelves[0].entries[0].id.clone();
        let show_page = ytm.page("playlist", &show_id, "fr").await.unwrap();
        println!(
            "show {show_id}: header={:?} tracks={} cont={}",
            show_page.header.as_ref().map(|h| (&h.title, &h.artist)),
            show_page.tracks.len(),
            show_page.continuation.is_some()
        );
        assert!(!show_page.tracks.is_empty());
        assert!(show_page.tracks.iter().all(|t| t.kind == Kind::Episode));
        assert!(show_page.tracks.iter().any(|t| t.duration > 0), "episodes should have parsed duration > 0");
        assert!(!show_page.tracks[0].artist.is_empty(), "episodes should inherit show artist");

        let cont_show_page = if show_page.continuation.is_some() {
            show_page
        } else {
            ytm.page("playlist", "MPSPPLSkidoCR8oB3HDB-QSDlwGYbjeb5Ra4wG", "fr").await.unwrap()
        };
        if let Some(tok) = &cont_show_page.continuation {
            let next_url = format!("{API}/browse?ctoken={tok}&continuation={tok}&type=next&prettyPrint=false");
            let cont_raw = ytm.post(next_url, json!({}), "fr").await.unwrap();
            let mut cont_tracks = Vec::new();
            let next_tok = parse::extract_playlist_continuation_into(&cont_raw, &mut cont_tracks);
            println!("show continuation: {} episodes, next_tok={:?}", cont_tracks.len(), next_tok.is_some());
            assert!(!cont_tracks.is_empty(), "podcast show continuation should yield episodes");
            assert!(cont_tracks.iter().any(|t| t.duration > 0));
        }
    });
}

/// Does a song answer with its clip? Run by hand: `cargo test -p seaow-music --lib live_clips -- --ignored --nocapture`.
#[test]
#[ignore = "uses the network"]
fn live_clips_are_found() {
    tauri::async_runtime::block_on(async {
        let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-live-test")));
        let mut found = 0;
        for query in ["daft punk get lucky", "the weeknd blinding lights", "adele hello", "stromae alors on danse"] {
            let search = parse::search(&ytm.call("search", json!({"query": query, "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"}), "en").await.unwrap());
            for e in search.entries.iter().filter(|e| e.kind == model::Kind::Track).take(2) {
                let clip = ytm.video_of(&e.id).await.unwrap();
                println!("{} | {} -> {:?}", e.title, e.artist, clip.as_ref().map(|v| if *v == e.id { "itself" } else { "its clip" }));
                found += usize::from(clip.is_some());
            }
        }
        assert!(found > 0, "no clip found for any of the songs");
    });
}

#[test]
fn load_full_playlist_serves_complete_cached_page_and_deduplicates_locks() {
    tauri::async_runtime::block_on(async {
        let ytm = Ytm::new(Auth::new(std::env::temp_dir().join("seaow-full-playlist-test")));
        let lock_a = ytm.playlist_fetch_lock("PLtest123").await;
        let lock_b = ytm.playlist_fetch_lock("VLPLtest123").await;
        assert!(Arc::ptr_eq(&lock_a, &lock_b));
        let mut_a = ytm.playlist_lock("PLtest123").await;
        let mut_b = ytm.playlist_lock("VLPLtest123").await;
        assert!(Arc::ptr_eq(&mut_a, &mut_b));

        let sample_page = Page {
            header: Some(model::Header {
                title: "Favorites Mix".into(),
                subtitle: "Playlist".into(),
                stats: "2 titres".into(),
                ..Default::default()
            }),
            tracks: vec![
                Entry {
                    id: "oldest_1".into(),
                    kind: Kind::Track,
                    title: "Oldest Song".into(),
                    ..Default::default()
                },
                Entry {
                    id: "newest_2".into(),
                    kind: Kind::Track,
                    title: "Newest Song".into(),
                    ..Default::default()
                },
            ],
            shelves: vec![],
            continuation: None,
            songs_playlist_id: None,
        };
        ytm.set_cached_page("page:playlist:PLtest123:fr".into(), sample_page);

        let loaded = ytm.page("playlist", "VLPLtest123", "fr").await.unwrap();
        assert!(loaded.continuation.is_none());
        assert_eq!(loaded.tracks.len(), 2);
        assert_eq!(loaded.tracks[0].id, "oldest_1");
        assert_eq!(loaded.tracks[1].id, "newest_2");

        // A newest-first playlist with a continuation token is served immediately from Page 1 without blocking
        let newest_first_partial = Page {
            header: Some(model::Header {
                title: "Favorites Mix".into(),
                subtitle: "Playlist".into(),
                stats: "1485 titres".into(),
                order: Some("newest-first".into()),
                ..Default::default()
            }),
            tracks: vec![Entry {
                id: "newest_top".into(),
                kind: Kind::Track,
                title: "Lose My Mind".into(),
                ..Default::default()
            }],
            shelves: vec![],
            continuation: Some("NEXT_PAGE_TOKEN".into()),
            songs_playlist_id: None,
        };
        ytm.set_cached_page("page:playlist:PLnewest123:fr".into(), newest_first_partial);
        let fast_loaded = ytm.page("playlist", "VLPLnewest123", "fr").await.unwrap();
        assert_eq!(fast_loaded.header.as_ref().and_then(|h| h.order.as_deref()), Some("newest-first"));
        assert_eq!(fast_loaded.tracks[0].id, "newest_top");
        assert_eq!(fast_loaded.continuation.as_deref(), Some("NEXT_PAGE_TOKEN"));
    });
}

#[test]
fn epoch_guarded_page_cache_skips_stale_snapshot_after_invalidate_playlist() {
    let dir = std::env::temp_dir().join(format!("seaow-ytm-epoch-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ytm = Ytm::new(Auth::new(dir.clone()));

    let snapshot_epoch = ytm.playlist_snapshot_epoch.load(Ordering::Acquire);
    // Simulate a concurrent yt playlist mutation before the slow fetch completes
    ytm.invalidate_playlist("PLedit123");

    let stale_page = Page {
        header: Some(model::Header {
            title: "Stale Playlist".into(),
            ..Default::default()
        }),
        tracks: vec![Entry {
            id: "stale_track".into(),
            kind: Kind::Track,
            title: "Stale".into(),
            ..Default::default()
        }],
        shelves: vec![],
        continuation: None,
        songs_playlist_id: None,
    };
    assert!(!ytm.set_cached_page_if_epoch(
        "page:playlist:PLedit123:en".into(),
        stale_page.clone(),
        snapshot_epoch
    ));
    assert!(ytm.get_cached_page("page:playlist:PLedit123:en").is_none());

    let fresh_epoch = ytm.playlist_snapshot_epoch.load(Ordering::Acquire);
    assert!(ytm.set_cached_page_if_epoch(
        "page:playlist:PLedit123:en".into(),
        stale_page,
        fresh_epoch
    ));
    assert!(ytm.get_cached_page("page:playlist:PLedit123:en").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn build_remove_playlist_actions_prefers_set_video_id_and_handles_duplicates_and_counterparts() {
    let entries = vec![
        Entry {
            id: "trackA".into(),
            kind: Kind::Track,
            title: "Mr. Know It All".into(),
            set_video_id: Some("SET_1".into()),
            ..Default::default()
        },
        Entry {
            id: "trackA".into(),
            kind: Kind::Track,
            title: "Mr. Know It All".into(),
            set_video_id: Some("SET_2".into()),
            ..Default::default()
        },
        Entry {
            id: "trackA_clip".into(),
            kind: Kind::Track,
            title: "Mr. Know It All (Video)".into(),
            set_video_id: Some("SET_3".into()),
            ..Default::default()
        },
        Entry {
            id: "otherTrack".into(),
            kind: Kind::Track,
            title: "Other".into(),
            set_video_id: Some("SET_OTHER".into()),
            ..Default::default()
        },
    ];

    // Direct + counterpart removal deduplicates setVideoIds and emits ACTION_REMOVE_VIDEO
    let actions = build_remove_playlist_actions(&entries, "trackA", Some("trackA_clip"), Some("SET_1"));
    assert_eq!(actions.len(), 3);
    assert_eq!(actions[0]["action"], "ACTION_REMOVE_VIDEO");
    assert_eq!(actions[0]["setVideoId"], "SET_1");
    assert_eq!(actions[0]["removedVideoId"], "trackA");
    assert_eq!(actions[1]["setVideoId"], "SET_2");
    assert_eq!(actions[2]["setVideoId"], "SET_3");
    assert_eq!(actions[2]["removedVideoId"], "trackA_clip");

    // Fallback when no setVideoId is known
    let fallback = build_remove_playlist_actions(&[], "trackB", Some("trackB_clip"), None);
    assert_eq!(fallback.len(), 2);
    assert_eq!(fallback[0]["action"], "ACTION_REMOVE_VIDEO_BY_VIDEO_ID");
    assert_eq!(fallback[0]["removedVideoId"], "trackB");
    assert_eq!(fallback[1]["action"], "ACTION_REMOVE_VIDEO_BY_VIDEO_ID");
    assert_eq!(fallback[1]["removedVideoId"], "trackB_clip");
}
