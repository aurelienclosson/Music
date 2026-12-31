//! Unit tests for [`crate::audio::AudioController`].

use engine::audio::Audio;
use engine::runtime::ResolvedPlaybackSource;

use super::AudioController;
use crate::model::Track;

fn track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: format!("Title {id}"),
        artist: "Artist".into(),
        artist_id: None,
        album: "Album".into(),
        album_id: None,
        set_video_id: None,
        duration_secs: 240,
        cover_url: None,
        hue: 30,
    }
}

#[test]
fn mid_track_retry_preserves_exact_position_instead_of_restarting_at_zero() {
    let mut audio = AudioController::open(None, 80, false, Audio::default());
    let (ep1, _) = audio.play_queue(vec![track("a1")], 0, false).unwrap();
    let src = ResolvedPlaybackSource::Stream {
        track_id: "a1".into(),
        url: "https://example.invalid/stream".into(),
        user_agent: "SeaowTest".into(),
        expires_at: 9999999999,
        ping_url: None,
    };
    audio.apply_resolved_source(ep1, &src, false).unwrap();
    audio.position_secs = 97.4;

    let (ep2, retry_trk) = audio.prepare_mid_track_retry().expect("first retry allowed");
    assert_eq!(retry_trk.id, "a1");
    assert_eq!(audio.pending_resume_secs, Some(97.4));
    let _ = audio.prepare_mid_track_retry().expect("second retry allowed");
    assert!(audio.prepare_mid_track_retry().is_none(), "third retry blocked");

    audio.playback_epoch = ep2;
    audio.pending_resume_secs = Some(97.4);
    audio.apply_resolved_source(ep2, &src, false).unwrap();
    assert_eq!(audio.last_applied_start_secs, Some(97.4));
    assert!((audio.position_secs - 97.4).abs() < 0.01);
}

#[test]
fn shuffle_preserves_current_track_and_restores_original_order() {
    let mut audio = AudioController::open(None, 80, false, Audio::default());
    let tracks: Vec<Track> = (0..10).map(|i| track(&format!("t{i}"))).collect();
    audio.play_queue(tracks.clone(), 4, false);
    assert_eq!(audio.current_track().unwrap().id, "t4");

    audio.toggle_shuffle();
    assert!(audio.shuffle);
    assert_eq!(audio.current_index, 0);
    assert_eq!(audio.current_track().unwrap().id, "t4");

    audio.toggle_shuffle();
    assert!(!audio.shuffle);
    assert_eq!(audio.current_index, 4);
    assert_eq!(audio.queue, tracks);
}

#[test]
fn play_next_and_add_to_queue_insert_at_expected_positions() {
    let mut audio = AudioController::open(None, 80, false, Audio::default());
    audio.play_queue(vec![track("a"), track("b")], 0, false);
    audio.play_next(track("next"));
    audio.add_to_queue(track("tail"));
    let ids: Vec<&str> = audio.queue.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["a", "next", "b", "tail"]);
}
