//! Unit and latency tests for [`super::TasteEngine`] covering implicit listening signal
//! classification and weights, Anti-15-Skips Session Pivot, Markov transition learning,
//! daypart and car/Bluetooth differentiation, non-destructive search re-ranking, local "For You
//! Now" shelf cold-start and diversity, atomic `0600` persistence/wipe, LRU bounds, and `< 2 ms`
//! scoring latency on 500-track playlists.

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use crate::catalog::model::{Entry, Kind, SearchResults};

use super::{
    classify_listen_event, Daypart, ListeningContext, TasteEngine, TasteSignal, TasteSignalKind,
    TasteTrackCandidate, MAX_TRACKS, MAX_TRANSITIONS_PER_TRACK,
};

fn temp_taste_path(label: &str) -> PathBuf {
    let mut salt = [0u8; 6];
    let _ = getrandom::fill(&mut salt);
    let hex: String = salt.iter().map(|b| format!("{b:02x}")).collect();
    std::env::temp_dir()
        .join(format!("seaow_taste_test_{label}_{hex}"))
        .join("taste.json")
}

fn cand(id: &str, title: &str, artist: &str, album: &str) -> TasteTrackCandidate {
    TasteTrackCandidate {
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        duration_secs: 210,
        cover_url: Some(format!("https://lh3.googleusercontent.com/{id}=w226-h226")),
    }
}

fn sig(
    kind: TasteSignalKind,
    track: TasteTrackCandidate,
    hour_of_day: u8,
    car_or_bluetooth: bool,
) -> TasteSignal {
    TasteSignal {
        kind,
        track,
        context: ListeningContext::new(hour_of_day, car_or_bluetooth),
        listened_secs: None,
        timestamp_secs: Some(1_760_000_000),
    }
}

#[test]
fn listen_event_classification_and_signal_scoring_separate_completed_from_fast_skip() {
    // Classification boundaries
    assert_eq!(classify_listen_event(5, 200, false), Some(TasteSignalKind::FastSkip));
    assert_eq!(classify_listen_event(25, 300, false), Some(TasteSignalKind::FastSkip)); // 8.3% < 15%
    assert_eq!(classify_listen_event(130, 200, false), Some(TasteSignalKind::LateSkip)); // 65% >= 60%
    assert_eq!(classify_listen_event(165, 200, false), Some(TasteSignalKind::Completed)); // 82.5% >= 80%
    assert_eq!(classify_listen_event(180, 600, false), Some(TasteSignalKind::Completed)); // >= 180s
    assert_eq!(classify_listen_event(9, 10, true), Some(TasteSignalKind::Completed)); // short interlude
    assert_eq!(classify_listen_event(70, 200, false), None); // neutral mid-skip (35%)

    let engine = TasteEngine::in_memory();
    let loved = cand("t_loved", "Digital Love", "Daft Punk", "Discovery");
    let skipped = cand("t_skip", "Skipped Song", "Skip Artist", "Skip Album");
    let neutral = cand("t_neutral", "Neutral Song", "Other Artist", "Other Album");

    engine.record_signal(sig(TasteSignalKind::Completed, loved.clone(), 14, false)).unwrap();
    engine.record_signal(sig(TasteSignalKind::Replayed, loved.clone(), 14, false)).unwrap();
    engine.record_signal(sig(TasteSignalKind::Liked, loved.clone(), 14, false)).unwrap();
    engine.record_signal(sig(TasteSignalKind::FastSkip, skipped.clone(), 14, false)).unwrap();

    let loved_stats = engine.track_stats("t_loved").unwrap();
    let skip_stats = engine.track_stats("t_skip").unwrap();
    let loved_artist = engine.artist_stats("Daft Punk").unwrap();
    let skip_artist = engine.artist_stats("Skip Artist").unwrap();

    assert!((loved_stats.pos_score - (1.2 + 1.6 + 2.0)).abs() < 1e-4);
    assert!((loved_artist.pos_score - (0.5 + 0.6 + 0.8)).abs() < 1e-4);
    assert!((skip_stats.neg_score - 1.5).abs() < 1e-4);
    assert!((skip_artist.neg_score - 0.7).abs() < 1e-4);
    assert!(loved_stats.bayesian_affinity() > 0.80);
    assert!(skip_stats.bayesian_affinity() < 0.35);

    let ranked = engine.rank_shuffle_queue(
        &[skipped.clone(), neutral.clone(), loved.clone()],
        None,
        &[],
        ListeningContext::new(14, false),
    );
    assert_eq!(ranked[0].id, "t_loved");
    assert_eq!(ranked[2].id, "t_skip");
}

#[test]
fn two_consecutive_fast_skips_trigger_immediate_session_pivot_away_from_skipped_cluster() {
    let engine = TasteEngine::in_memory();
    let morning = ListeningContext::new(9, false);

    let rut_a1 = cand("rut_1", "Heavy Riff 1", "Metal Band", "Iron Album");
    let rut_a2 = cand("rut_2", "Heavy Riff 2", "Metal Band", "Iron Album");
    let rut_a3 = cand("rut_3", "Heavy Riff 3", "Metal Band", "Iron Album");
    let rut_b1 = cand("rut_b1", "Heavy Riff B", "Sludge Band", "Rust Album");
    let contrast_morning = cand("chill_1", "Morning Sun", "Khruangbin", "Mordechai");
    let contrast_other = cand("chill_2", "Soft Breeze", "Bonobo", "Migration");

    // Establish historical Morning completion for contrast_morning and even higher global affinity
    // for Metal Band so that WITHOUT pivot mode Metal Band would normally dominate.
    for _ in 0..3 {
        engine.record_signal(sig(TasteSignalKind::Completed, rut_a3.clone(), 20, false)).unwrap();
    }
    engine
        .record_signal(sig(TasteSignalKind::Completed, contrast_morning.clone(), 9, false))
        .unwrap();

    // User fast-skips two tracks in a row from Metal Band / Sludge Band -> Session Pivot activates!
    engine.record_signal(sig(TasteSignalKind::FastSkip, rut_a1.clone(), 9, false)).unwrap();
    assert!(!engine.summary().session_pivot_active);
    assert_eq!(engine.summary().consecutive_fast_skips, 1);

    engine.record_signal(sig(TasteSignalKind::FastSkip, rut_a2.clone(), 9, false)).unwrap();
    assert!(engine.summary().session_pivot_active);
    assert_eq!(engine.summary().consecutive_fast_skips, 2);

    let pool = vec![
        rut_a1.clone(),
        rut_a2.clone(),
        rut_a3.clone(),
        rut_b1.clone(),
        contrast_morning.clone(),
        contrast_other.clone(),
    ];
    let scored = engine.rank_shuffle_queue_scored(&pool, Some("rut_2"), &[], morning);
    assert!(scored[0].pivot_active);
    // Immediately steers to contrasting morning favorite, NOT rut_a3 from skipped artist Metal Band!
    assert_eq!(scored[0].track.id, "chill_1");
    assert_ne!(scored[0].track.artist, "Metal Band");
    assert_ne!(scored[1].track.artist, "Metal Band");

    // Verify rut_a3 (same skipped artist) sits well below contrasting tracks despite prior history.
    let pos_contrast = scored.iter().position(|s| s.track.id == "chill_2").unwrap();
    let pos_rut3 = scored.iter().position(|s| s.track.id == "rut_3").unwrap();
    assert!(pos_contrast < pos_rut3);

    // LateSkip (>= 60%) resets consecutive_fast_skips and exits pivot mode.
    engine.record_signal(sig(TasteSignalKind::LateSkip, contrast_other.clone(), 9, false)).unwrap();
    assert_eq!(engine.summary().consecutive_fast_skips, 0);
    assert!(!engine.summary().session_pivot_active);
}

#[test]
fn manual_search_pick_resets_skip_streak_and_anchors_session_vibe() {
    let engine = TasteEngine::in_memory();
    let skip1 = cand("s1", "Skip One", "Skipper", "A");
    let skip2 = cand("s2", "Skip Two", "Skipper", "A");
    let anchor = cand("anc", "Genesis", "Justice", "Cross");
    let follow = cand("fol", "D.A.N.C.E.", "Justice", "Cross");
    let related = cand("rel", "Nightcall", "Kavinsky", "OutRun");
    let unrelated = cand("unr", "Random", "Unrelated", "Z");

    // Learn artist relation Justice -> Kavinsky and track transition anc -> rel.
    engine.record_signal(sig(TasteSignalKind::Completed, anchor.clone(), 21, false)).unwrap();
    engine.record_signal(sig(TasteSignalKind::Completed, related.clone(), 21, false)).unwrap();

    // Trigger pivot mode via 2 fast skips.
    engine.record_signal(sig(TasteSignalKind::FastSkip, skip1.clone(), 21, false)).unwrap();
    engine.record_signal(sig(TasteSignalKind::FastSkip, skip2.clone(), 21, false)).unwrap();
    assert!(engine.summary().session_pivot_active);

    // User manually searches and picks Justice's Genesis -> resets pivot & anchors session.
    engine
        .record_signal(sig(TasteSignalKind::ManualSearchPick, anchor.clone(), 21, false))
        .unwrap();
    assert_eq!(engine.summary().consecutive_fast_skips, 0);
    assert!(!engine.summary().session_pivot_active);

    let next = engine
        .pick_next_smart_track(
            &[unrelated, skip1, follow, related.clone()],
            Some("anc"),
            &[],
            ListeningContext::new(21, false),
        )
        .unwrap();
    assert_eq!(next.id, "rel");
}

#[test]
fn markov_transition_learning_and_lru_bounds_enforced() {
    let engine = TasteEngine::in_memory();
    let track_a = cand("tr_a", "Intro", "Artist A", "Album A");
    let track_b = cand("tr_b", "Next Flow", "Artist B", "Album B");
    let track_c = cand("tr_c", "Alt Track", "Artist C", "Album C");
    let track_d = cand("tr_d", "Other Track", "Artist D", "Album D");

    // Repeatedly listen A -> B so Markov edge A -> B builds strong weight.
    for _ in 0..3 {
        engine.record_signal(sig(TasteSignalKind::Completed, track_a.clone(), 15, false)).unwrap();
        engine.record_signal(sig(TasteSignalKind::Completed, track_b.clone(), 15, false)).unwrap();
    }
    // Give C and D identical completion counts (unrelated to A).
    for _ in 0..3 {
        engine.record_signal(sig(TasteSignalKind::Completed, track_c.clone(), 15, false)).unwrap();
        engine.record_signal(sig(TasteSignalKind::Completed, track_d.clone(), 15, false)).unwrap();
    }

    let stats_a = engine.track_stats("tr_a").unwrap();
    assert!((stats_a.transition_weight_to("tr_b") - 3.0).abs() < 1e-4);

    // When currently playing A, B must win as the next Smart Flow track due to Markov boost.
    let next = engine
        .pick_next_smart_track(
            &[track_a.clone(), track_c.clone(), track_d.clone(), track_b.clone()],
            Some("tr_a"),
            &[],
            ListeningContext::new(15, false),
        )
        .unwrap();
    assert_eq!(next.id, "tr_b");

    // Verify outgoing transition cap (<= 16 per track).
    for i in 0..25 {
        let target = cand(&format!("edge_{i}"), &format!("Edge {i}"), "Artist E", "E");
        engine.record_signal(sig(TasteSignalKind::Completed, track_a.clone(), 15, false)).unwrap();
        engine.record_signal(sig(TasteSignalKind::Completed, target, 15, false)).unwrap();
    }
    let stats_a_capped = engine.track_stats("tr_a").unwrap();
    assert!(stats_a_capped.transitions.len() <= MAX_TRANSITIONS_PER_TRACK);
    // Strongest edge A -> B (weight 3.0) must survive truncation over weight-1.0 edges.
    assert!((stats_a_capped.transition_weight_to("tr_b") - 3.0).abs() < 1e-4);
}

#[test]
fn daypart_morning_vs_night_and_car_context_differentiation_and_for_you_now_shelf() {
    assert_eq!(Daypart::from_hour(5), Daypart::Morning);
    assert_eq!(Daypart::from_hour(11), Daypart::Morning);
    assert_eq!(Daypart::from_hour(12), Daypart::Day);
    assert_eq!(Daypart::from_hour(17), Daypart::Day);
    assert_eq!(Daypart::from_hour(18), Daypart::Evening);
    assert_eq!(Daypart::from_hour(22), Daypart::Evening);
    assert_eq!(Daypart::from_hour(23), Daypart::Night);
    assert_eq!(Daypart::from_hour(3), Daypart::Night);

    let engine = TasteEngine::in_memory();
    let morning_1 = cand("m_1", "Espresso Groove", "Parcels", "Day/Night");
    let morning_2 = cand("m_2", "Sunrise Run", "L'Imperatrice", "Tako Tsubo");
    let night_1 = cand("n_1", "Midnight Ambient", "Nils Frahm", "Spaces");
    let night_2 = cand("n_2", "Late Rain", "Four Tet", "There Is Love In You");

    // Cold start (< 3 signals): For You Now must stay empty.
    engine.record_signal(sig(TasteSignalKind::Completed, morning_1.clone(), 8, false)).unwrap();
    engine.record_signal(sig(TasteSignalKind::Completed, night_1.clone(), 23, false)).unwrap();
    assert!(engine.build_for_you_now(12, ListeningContext::new(8, false)).is_empty());

    // Add balanced completions: morning tracks at 8:00, night tracks at 23:00.
    for _ in 0..3 {
        engine.record_signal(sig(TasteSignalKind::Completed, morning_1.clone(), 8, false)).unwrap();
        engine.record_signal(sig(TasteSignalKind::Completed, morning_2.clone(), 9, false)).unwrap();
        engine.record_signal(sig(TasteSignalKind::Completed, night_1.clone(), 23, false)).unwrap();
        engine.record_signal(sig(TasteSignalKind::Completed, night_2.clone(), 1, false)).unwrap();
    }

    let pool = vec![morning_1.clone(), morning_2.clone(), night_1.clone(), night_2.clone()];

    // Morning context ranks Morning tracks ahead of Night tracks.
    let morning_ranked = engine.rank_shuffle_queue(&pool, None, &[], ListeningContext::new(8, false));
    assert!(morning_ranked[0].id.starts_with("m_"));
    assert!(morning_ranked[1].id.starts_with("m_"));

    // Night context flips ranking so Night tracks lead!
    let night_ranked = engine.rank_shuffle_queue(&pool, None, &[], ListeningContext::new(23, false));
    assert!(night_ranked[0].id.starts_with("n_"));
    assert!(night_ranked[1].id.starts_with("n_"));

    // Local "For You Now" shelf mirrors the active daypart cleanly.
    let morning_shelf = engine.build_for_you_now(2, ListeningContext::new(8, false));
    assert_eq!(morning_shelf.len(), 2);
    assert!(morning_shelf.iter().all(|t| t.id.starts_with("m_")));

    let night_shelf = engine.build_for_you_now(2, ListeningContext::new(23, false));
    assert_eq!(night_shelf.len(), 2);
    assert!(night_shelf.iter().all(|t| t.id.starts_with("n_")));
}

#[test]
fn search_reranking_preserves_catalog_promotes_favorites_demotes_chronic_skips_and_protects_exact() {
    let engine = TasteEngine::in_memory();
    let fav = cand("s_fav", "Around the World", "Daft Punk", "Homework");
    let chronic_skip = cand("s_bad", "Around the World (Annoying Remix)", "Remix DJ", "Mix");

    // Build favorite history + chronic fast-skip history (3 fast skips, 0 completions).
    engine.record_signal(sig(TasteSignalKind::Completed, fav.clone(), 19, false)).unwrap();
    engine.record_signal(sig(TasteSignalKind::Liked, fav.clone(), 19, false)).unwrap();
    for _ in 0..3 {
        engine.record_signal(sig(TasteSignalKind::FastSkip, chronic_skip.clone(), 19, false)).unwrap();
    }
    assert!(engine.track_stats("s_bad").unwrap().is_chronically_skipped());

    let top_card = Entry {
        kind: Kind::Artist,
        id: "UCdaftpunk".into(),
        title: "Daft Punk".into(),
        ..Default::default()
    };
    let album_entry = Entry {
        kind: Kind::Album,
        id: "MPREb_homework".into(),
        title: "Homework".into(),
        artist: "Daft Punk".into(),
        ..Default::default()
    };
    let raw = SearchResults {
        top: Some(top_card.clone()),
        entries: vec![
            Entry {
                kind: Kind::Track,
                id: "s_neutral".into(),
                title: "Around the World (Live)".into(),
                artist: "Other Band".into(),
                ..Default::default()
            },
            album_entry.clone(),
            Entry {
                kind: Kind::Track,
                id: "s_bad".into(),
                title: "Around the World (Annoying Remix)".into(),
                artist: "Remix DJ".into(),
                ..Default::default()
            },
            Entry {
                kind: Kind::Track,
                id: "s_fav".into(),
                title: "Around the World".into(),
                artist: "Daft Punk".into(),
                ..Default::default()
            },
        ],
    };

    let reranked = engine.rerank_search_results(raw.clone(), ListeningContext::new(19, false));
    // Full catalog preserved (top untouched, exact length, album stays in slot 1).
    assert_eq!(reranked.top, Some(top_card));
    assert_eq!(reranked.entries.len(), 4);
    assert_eq!(reranked.entries[1], album_entry);

    let song_ids: Vec<&str> = reranked
        .entries
        .iter()
        .filter(|e| e.kind == Kind::Track)
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(song_ids[0], "s_fav");
    assert_eq!(song_ids[2], "s_bad");

    // Intentional exact-title search keeps exact text match at rank 0 even if another song is liked.
    let exact_query_res = engine.rerank_search_results_for_query(
        raw,
        Some("Around the World (Live)"),
        ListeningContext::new(19, false),
    );
    let exact_song_ids: Vec<&str> = exact_query_res
        .entries
        .iter()
        .filter(|e| e.kind == Kind::Track)
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(exact_song_ids[0], "s_neutral");
    assert_eq!(exact_song_ids[2], "s_bad");
}

#[test]
fn atomic_persist_reload_permissions_corrupt_recovery_and_wipe_on_reset() {
    let path = temp_taste_path("persist");
    let root = path.parent().unwrap().to_path_buf();
    let _ = fs::remove_dir_all(&root);

    let engine = TasteEngine::open(path.clone());
    let t1 = cand("p1", "Veridis Quo", "Daft Punk", "Discovery");
    let t2 = cand("p2", "Voyager", "Daft Punk", "Discovery");
    engine.record_signal(sig(TasteSignalKind::Completed, t1.clone(), 22, true)).unwrap();
    engine.record_signal(sig(TasteSignalKind::Completed, t2.clone(), 22, true)).unwrap();
    engine.record_signal(sig(TasteSignalKind::Liked, t2.clone(), 22, true)).unwrap();
    assert!(path.exists());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Reload from disk into a fresh TasteEngine instance and verify affinity + Markov transition.
    let reloaded = TasteEngine::open(path.clone());
    assert_eq!(reloaded.summary().total_signals, 3);
    assert_eq!(reloaded.summary().tracked_songs, 2);
    let p1_stats = reloaded.track_stats("p1").unwrap();
    assert!((p1_stats.transition_weight_to("p2") - 1.0).abs() < 1e-4);
    assert_eq!(reloaded.build_for_you_now(5, ListeningContext::new(22, true)).len(), 2);

    // Wipe cleanly on sign-out / reset.
    reloaded.reset_and_delete().unwrap();
    assert!(!path.exists());
    assert_eq!(reloaded.summary().total_signals, 0);
    assert_eq!(reloaded.summary().tracked_songs, 0);

    // Corrupt file on disk must never crash startup; engine recovers cleanly.
    fs::create_dir_all(&root).unwrap();
    fs::write(&path, b"{not valid json!!!").unwrap();
    let recovered = TasteEngine::open(path.clone());
    assert_eq!(recovered.summary().total_signals, 0);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn lru_eviction_caps_profile_at_2000_tracks() {
    let engine = TasteEngine::in_memory();
    for i in 0..(MAX_TRACKS + 25) {
        let mut s = sig(
            TasteSignalKind::Completed,
            cand(&format!("trk_{i:04}"), &format!("Track {i}"), "Artist", "Album"),
            13,
            false,
        );
        s.timestamp_secs = Some(1_760_000_000 + i as u64);
        engine.record_signal(s).unwrap();
    }
    assert_eq!(engine.summary().tracked_songs, MAX_TRACKS);
    // Oldest track evicted, newest track retained.
    assert!(engine.track_stats("trk_0000").is_none());
    assert!(engine.track_stats(&format!("trk_{:04}", MAX_TRACKS + 24)).is_some());
}

#[test]
fn rank_500_track_playlist_runs_under_2ms_and_avoids_recency_and_artist_clumps() {
    let engine = TasteEngine::in_memory();
    let mut playlist = Vec::with_capacity(500);
    for i in 0..500 {
        playlist.push(cand(
            &format!("pl_{i:03}"),
            &format!("Track {i}"),
            &format!("Artist {}", i % 25),
            &format!("Album {}", i % 40),
        ));
    }

    // Seed realistic history across 40 tracks.
    for (i, item) in playlist.iter().enumerate().take(40) {
        let kind = if i % 5 == 0 {
            TasteSignalKind::FastSkip
        } else {
            TasteSignalKind::Completed
        };
        engine
            .record_signal(sig(kind, item.clone(), (i % 24) as u8, i % 3 == 0))
            .unwrap();
    }

    let recent: Vec<String> = (0..10).map(|i| format!("pl_{i:03}")).collect();
    let ctx = ListeningContext::new(20, true);

    // Warm up allocator once, then measure 5 consecutive full 500-track rankings to filter out
    // single-run OS thread preemption jitter during parallel workspace test execution.
    let _warm = engine.rank_shuffle_queue(&playlist, Some("pl_010"), &recent, ctx);
    let mut ranked = Vec::new();
    let mut samples_us = [0u128; 5];
    for sample in &mut samples_us {
        let start = Instant::now();
        ranked = engine.rank_shuffle_queue(&playlist, Some("pl_010"), &recent, ctx);
        *sample = start.elapsed().as_micros();
    }
    samples_us.sort_unstable();
    let median_us = samples_us[2];

    assert_eq!(ranked.len(), 500);
    // Neither current track nor recent tracks may appear near the head of the queue.
    assert!(!recent.contains(&ranked[0].id));
    assert_ne!(ranked[0].id, "pl_010");
    // Verify no back-to-back same artist in the first 30 queued tracks.
    for pair in ranked.iter().take(30).collect::<Vec<_>>().windows(2) {
        assert_ne!(
            pair[0].artist, pair[1].artist,
            "unexpected back-to-back artist clump: {}",
            pair[0].artist
        );
    }

    assert!(
        median_us < 2_000,
        "500-track Smart Flow ranking median took {median_us} us (samples={samples_us:?}, budget < 2000 us)"
    );
}
