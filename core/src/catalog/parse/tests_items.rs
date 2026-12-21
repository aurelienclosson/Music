//! Unit tests for item renderers, navigation credits, search results, clip matching, and lyrics.

use serde_json::{json, Value};

use crate::catalog::model::{ArtistRef, Entry, Kind, LyricLine, Page, PlaylistChoice};

use super::items::card;
use super::navigation::{credits, parse_duration, plain_credit};
use super::*;

pub(super) fn artist_run(name: &str, id: &str) -> Value {
    json!({"text": name, "navigationEndpoint": {"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}})
}

pub(super) fn album_run(name: &str, id: &str) -> Value {
    json!({"text": name, "navigationEndpoint": {"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ALBUM"}}}}})
}

pub(super) fn song_row(video: &str, title: &str) -> Value {
    json!({"musicResponsiveListItemRenderer": {
        "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [
            {"url": "https://img/small", "width": 60}, {"url": "https://img/big", "width": 120}]}}},
        "flexColumns": [
            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": title, "navigationEndpoint": {"watchEndpoint": {"videoId": video}}}]}}},
            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                {"text": "Titre"}, {"text": " \u{2022} "}, artist_run("Daft Punk", "UC1"), {"text": " \u{2022} "}, album_run("Discovery", "MPREb_1"), {"text": " \u{2022} "}, {"text": "4:02"}]}}}
        ],
        "badges": [{"musicInlineBadgeRenderer": {"icon": {"iconType": "MUSIC_EXPLICIT_BADGE"}}}]
    }})
}

#[test]
fn a_search_song_has_its_artist_album_duration_and_best_cover() {
    let row = song_row("vid1", "One More Time");
    let e = list_item(&row["musicResponsiveListItemRenderer"], true).unwrap();
    assert_eq!(e.kind, Kind::Track);
    assert_eq!(e.id, "vid1");
    assert_eq!(e.title, "One More Time");
    assert_eq!((e.artist.as_str(), e.artist_id.as_deref()), ("Daft Punk", Some("UC1")));
    assert_eq!((e.album.as_str(), e.album_id.as_deref()), ("Discovery", Some("MPREb_1")));
    assert_eq!(e.duration, 242);
    assert_eq!(e.cover.as_deref(), Some("https://img/big"));
    assert!(e.explicit);
    // The translated label ("Titre") is dropped from the subtitle.
    assert_eq!(e.subtitle, "Daft Punk \u{2022} Discovery \u{2022} 4:02");
}

#[test]
fn what_an_entry_is_comes_from_where_it_points() {
    let tile = |page_type: &str, id: &str| {
        json!({"title": {"runs": [{"text": "X"}]}, "navigationEndpoint": {"browseEndpoint": {"browseId": id,
            "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": page_type}}}}})
    };
    assert_eq!(two_row(&tile("MUSIC_PAGE_TYPE_ALBUM", "MPREb_x")).unwrap().kind, Kind::Album);
    assert_eq!(two_row(&tile("MUSIC_PAGE_TYPE_ARTIST", "UCx")).unwrap().kind, Kind::Artist);
    assert_eq!(two_row(&tile("MUSIC_PAGE_TYPE_LIBRARY_ARTIST", "UCx")).unwrap().kind, Kind::Artist);
    assert_eq!(two_row(&tile("MUSIC_PAGE_TYPE_USER_CHANNEL", "UCx")).unwrap().kind, Kind::Profile);
    let playlist = two_row(&tile("MUSIC_PAGE_TYPE_PLAYLIST", "VLPL123")).unwrap();
    assert_eq!((playlist.kind, playlist.id.as_str()), (Kind::Playlist, "PL123"), "the VL prefix is dropped");

    let mix = json!({"title": {"runs": [{"text": "Mix"}]}, "navigationEndpoint": {"watchPlaylistEndpoint": {"playlistId": "RDabc"}}});
    assert_eq!(two_row(&mix).unwrap().kind, Kind::Playlist);

    let episode = json!({"title": {"runs": [{"text": "Ep", "navigationEndpoint": {"watchEndpoint": {"videoId": "e1",
        "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_PODCAST_EPISODE"}}}}}]}});
    assert_eq!(two_row(&episode).unwrap().kind, Kind::Episode);
    assert!(two_row(&json!({"title": {"runs": [{"text": "No link"}]}})).is_none());
}

#[test]
fn search_groups_everything_once_and_reads_the_top_card() {
    let response = json!({"contents": {"sectionListRenderer": {"contents": [
        {"musicCardShelfRenderer": {
            "title": {"runs": [{"text": "Daft Punk", "navigationEndpoint": {"browseEndpoint": {"browseId": "UC1",
                "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}}]},
            "subtitle": {"runs": [{"text": "Artiste"}, {"text": " \u{2022} "}, {"text": "79 M"}]},
            "contents": [song_row("vid1", "One More Time")]}},
        {"itemSectionRenderer": {"contents": [song_row("vid1", "One More Time"), song_row("vid2", "Aerodynamic")]}}
    ]}}});
    let r = search(&response);
    let top = r.top.unwrap();
    assert_eq!((top.kind, top.id.as_str(), top.subtitle.as_str()), (Kind::Artist, "UC1", "79 M"));
    let ids: Vec<&str> = r.entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["vid1", "vid2"], "a song seen twice is listed once");

    // A song under an artist's card that names no artist belongs to that artist.
    let bare = json!({"musicResponsiveListItemRenderer": {"flexColumns": [
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Solo", "navigationEndpoint": {"watchEndpoint": {"videoId": "v3"}}}]}}},
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Titre"}, {"text": " \u{2022} "}, {"text": "3:00"}]}}}]}});
    let with_card = json!({"a": [{"musicCardShelfRenderer": {
        "title": {"runs": [{"text": "Daft Punk", "navigationEndpoint": {"browseEndpoint": {"browseId": "UC1",
            "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}}]},
        "contents": [bare]}}]});
    let solo = &search(&with_card).entries[0];
    assert_eq!((solo.artist.as_str(), solo.artist_id.as_deref(), solo.duration), ("Daft Punk", Some("UC1"), 180));
}

#[test]
fn list_item_extracts_video_entries_and_clips_correctly() {
    // 1. Music video with MUSIC_VIDEO_TYPE_OMV
    let omv = json!({
        "musicResponsiveListItemRenderer": {
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Clip Title", "navigationEndpoint": {
                    "watchEndpoint": {
                        "videoId": "clip123",
                        "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_OMV"}}
                    }
                }}]}}},
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                    {"text": "Artist Name", "navigationEndpoint": {"browseEndpoint": {"browseId": "UCchannel1"}}}
                ]}}}
            ]
        }
    });
    let e1 = list_item(&omv, false).unwrap();
    assert_eq!(e1.kind, Kind::Track);
    assert_eq!(e1.id, "clip123");
    assert_eq!(e1.artist, "Artist Name");
    assert_eq!(e1.artist_id.as_deref(), Some("UCchannel1"));
    assert!(e1.has_video_clip);

    // 1b. Audio-only Art Track (ATV) and uploaded locker track (PRIVATELY_OWNED_TRACK) MUST have has_video_clip == false
    for non_clip_mvt in [
        "MUSIC_VIDEO_TYPE_ATV",
        "MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK",
    ] {
        let atv = json!({
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Studio Song", "navigationEndpoint": {
                    "watchEndpoint": {
                        "videoId": "atv123",
                        "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": non_clip_mvt}}
                    }
                }}]}}}
            ]
        });
        let parsed = list_item(&atv, false).unwrap();
        assert_eq!(parsed.kind, Kind::Track);
        assert!(!parsed.has_video_clip, "{non_clip_mvt} must not set has_video_clip");
    }

    // 1c. UGC and OFFICIAL_SOURCE_MUSIC set has_video_clip == true
    for clip_mvt in [
        "MUSIC_VIDEO_TYPE_UGC",
        "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC",
    ] {
        let ugc = json!({
            "title": {"runs": [{"text": "Video Tile", "navigationEndpoint": {
                "watchEndpoint": {
                    "videoId": "ugc123",
                    "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": clip_mvt}}
                }
            }}]}
        });
        let parsed = two_row(&ugc).unwrap();
        assert_eq!(parsed.kind, Kind::Track);
        assert!(parsed.has_video_clip, "{clip_mvt} must set has_video_clip");
    }

    // 2. watchPlaylistEndpoint with bare videoId -> has_video_clip == false
    let pl_video = json!({
        "flexColumns": [
            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Song In Mix", "navigationEndpoint": {
                "watchPlaylistEndpoint": {"playlistId": "RDAMVMabc", "videoId": "mixVideo1"}
            }}]}}}
        ]
    });
    let e2 = list_item(&pl_video, false).unwrap();
    assert_eq!(e2.kind, Kind::Track);
    assert_eq!(e2.id, "mixVideo1");
    assert!(!e2.has_video_clip);

    // 3. Title has no navigationEndpoint, but thumbnail play button has command watchEndpoint
    let play_btn = json!({
        "flexColumns": [
            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Hover Song"}]}}}
        ],
        "overlay": {
            "musicItemThumbnailOverlayRenderer": {
                "content": {
                    "musicPlayButtonRenderer": {
                        "command": {"watchEndpoint": {"videoId": "btnVideo1"}}
                    }
                }
            }
        }
    });
    let e3 = list_item(&play_btn, false).unwrap();
    assert_eq!(e3.kind, Kind::Track);
    assert_eq!(e3.id, "btnVideo1");
    assert!(!e3.has_video_clip);

    // 4. playlistItemData videoId -> has_video_clip == false
    let item_data = json!({
        "flexColumns": [
            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Item Data Song"}]}}}
        ],
        "playlistItemData": {"videoId": "dataVideo1"}
    });
    let e4 = list_item(&item_data, false).unwrap();
    assert_eq!(e4.kind, Kind::Track);
    assert_eq!(e4.id, "dataVideo1");
    assert!(!e4.has_video_clip);
}

#[test]
fn suggestions_come_out_clean_and_unique() {
    let r = |q: &str| json!({"searchSuggestionRenderer": {"suggestion": {"runs": [{"text": q}]}}});
    let response = json!({"contents": [{"searchSuggestionsSectionRenderer": {"contents": [r("daft punk"), r("daft punk "), r("daft punk get lucky")]}}]});
    assert_eq!(suggestions(&response), ["daft punk", "daft punk get lucky"]);
}

#[test]
fn durations() {
    assert_eq!(parse_duration("4:02"), Some(242));
    assert_eq!(parse_duration("1:02:03"), Some(3723));
    assert_eq!(parse_duration("52 M lectures"), None);
    assert_eq!(parse_duration("2013"), None);
    assert_eq!(parse_duration(""), None);
}

#[test]
fn garbage_does_not_panic() {
    assert!(list_item(&json!({}), true).is_none());
    assert_eq!(page(&json!(null)), Page::default());
    assert!(search(&json!([1, "a", {"b": null}])).entries.is_empty());
}

#[test]
fn every_credited_artist_keeps_its_own_link() {
    let runs = [artist_run("Imagine Dragons", "UC1"), json!({"text": ", "}), artist_run("JID", "UC2"), json!({"text": " & "}), artist_run("JID", "UC2"), album_run("Arcane", "MPREb_1")];
    let mut e = Entry::default();
    credits(runs.iter(), &mut e);
    assert_eq!(e.artists, vec![ArtistRef { name: "Imagine Dragons".into(), id: "UC1".into() }, ArtistRef { name: "JID".into(), id: "UC2".into() }]);
    assert_eq!((e.artist.as_str(), e.artist_id.as_deref(), e.album.as_str()), ("Imagine Dragons, JID", Some("UC1"), "Arcane"));
}

// Synthetic renderer matching the exact metadata observed in the native Quick picks UI;
// no account response, identifiers or credentials are persisted in this fixture.
fn plain_quick_pick(metadata: &str) -> Value {
    json!({"musicResponsiveListItemRenderer": {"flexColumns": [
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Bad News", "navigationEndpoint": {"watchEndpoint": {"videoId": "syntheticBadNews"}}}]}}},
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": metadata}]}}}
    ]}})
}

#[test]
fn quick_picks_keep_plain_artist_credits_separate_from_counts_and_repeated_titles() {
    let row = plain_quick_pick("Stellar, black gryph0n et baasik • 9 M lectures • Bad News");
    let entry = list_item(&row, false).unwrap();
    assert_eq!(entry.title, "Bad News");
    assert_eq!(entry.artist, "Stellar, black gryph0n et baasik");
    assert_eq!(entry.artist_id, None, "a plain credit cannot invent a browse endpoint");
    assert!(entry.artists.is_empty());
    assert_eq!(entry.duration, 0, "a play count is not a duration");
    assert_eq!(entry.subtitle, "Stellar, black gryph0n et baasik • 9 M lectures • Bad News");
}

#[test]
fn numeric_artist_names_are_preserved_while_metadata_counts_never_become_credits() {
    for name in ["50 Cent", "2 Chainz", "100 gecs", "311", "1991"] {
        let row = plain_quick_pick(&format!("{name} • 9 M lectures • Bad News • 3:07"));
        let entry = list_item(&row, false).unwrap();
        assert_eq!(entry.artist, name);
        assert_eq!(entry.duration, 187);
    }
    for metadata in ["9 M lectures • Bad News • 3:07", "259 lectures • Bad News", "3:07 • Bad News"] {
        let entry = list_item(&plain_quick_pick(metadata), false).unwrap();
        assert!(entry.artist.is_empty(), "not a credit: {metadata}");
    }
}

#[test]
fn a_plain_credit_may_match_the_track_or_album_title() {
    for (name, title, album) in [("The xx", "Intro", "The xx"), ("Black Sabbath", "Black Sabbath", "Black Sabbath"), ("Iron Maiden", "Iron Maiden", "Iron Maiden")] {
        let mut row = plain_quick_pick(&format!("{name} • 9 M lectures • {album}"));
        row["musicResponsiveListItemRenderer"]["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"][0]["text"] = json!(title);
        let entry = list_item(&row, false).unwrap();
        assert_eq!(entry.artist, name);
        assert_eq!(entry.artist_id, None);
    }
    let album = Entry { kind: Kind::Album, ..Entry::default() };
    let track = Entry { kind: Kind::Track, ..Entry::default() };
    assert_eq!(plain_credit("1991", &track).as_deref(), Some("1991"));
    assert_eq!(plain_credit("1991", &album), None, "a bare album subtitle is a release year");
    assert_eq!(plain_credit("1991 • 9 M views", &album).as_deref(), Some("1991"), "additional context must not be erased speculatively");
}

#[test]
fn tile_and_search_card_metadata_do_not_confuse_view_counts_with_duration() {
    let tile = json!({"title": {"runs": [{"text": "Bad News", "navigationEndpoint": {"watchEndpoint": {"videoId": "syntheticBadNews"}}}]},
        "subtitle": {"runs": [{"text": "Stellar • 9 M lectures • 3:07"}]}});
    let entry = two_row(&tile).unwrap();
    assert_eq!(entry.artist, "Stellar");
    assert_eq!(entry.duration, 187);
    let card_data = json!({"title": tile["title"], "subtitle": {"runs": [{"text": "Song"}, {"text": " • "}, {"text": "9 M"}]}});
    let entry = card(&card_data).unwrap();
    assert!(entry.artist.is_empty());
    assert_eq!(entry.duration, 0);
    assert_eq!(parse_duration("3:99"), None);
    assert_eq!(parse_duration("1:99:00"), None);
}

#[test]
fn podcast_show_credits_and_episode_durations_remain_structured() {
    let episode = json!({"title": {"runs": [{"text": "Épisode 50", "navigationEndpoint": {"watchEndpoint": {"videoId": "syntheticEpisode", "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_PODCAST_EPISODE"}}}}}]},
        "subtitle": {"runs": [{"text": "Ondes Nocturnes", "navigationEndpoint": {"browseEndpoint": {"browseId": "MPSPsyntheticShow", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE"}}}}}, {"text": " • "}, {"text": "1 h 12 min"}]}});
    let entry = two_row(&episode).unwrap();
    assert_eq!(entry.kind, Kind::Episode);
    assert_eq!(entry.artist, "Ondes Nocturnes");
    assert_eq!(entry.artist_id, None, "a show is not an invented artist channel");
    assert_eq!(entry.album_id.as_deref(), Some("MPSPsyntheticShow"));
    assert_eq!(entry.duration, 4320);
}

#[test]
fn playlist_choices_are_read() {
    let v = serde_json::json!({"contents": [{"addToPlaylistRenderer": {"playlists": [
        {"playlistAddToOptionRenderer": {"playlistId": "PL1", "title": {"runs": [{"text": "Mix"}]}, "containsSelectedVideos": "ALL"}},
        {"playlistAddToOptionRenderer": {"playlistId": "PL2", "title": {"runs": [{"text": "Calm"}]}, "containsSelectedVideos": "NONE"}},
        {"playlistAddToOptionRenderer": {"title": {"runs": [{"text": "No id"}]}}}]}}]});
    assert_eq!(
        playlist_choices(&v),
        vec![PlaylistChoice { id: "PL1".into(), title: "Mix".into(), contains: true }, PlaylistChoice { id: "PL2".into(), title: "Calm".into(), contains: false }]
    );
    assert!(playlist_choices(&serde_json::json!({})).is_empty());
}

#[test]
fn the_clip_of_a_song_is_picked_among_the_videos() {
    let song = Played { id: "songAAAAAAA".into(), title: "Get Lucky (feat. Pharrell Williams)".into(), artist: "Daft Punk".into(), seconds: 248, clip: false, counterpart: None };
    let video = |id: &str, title: &str, artist: &str, secs: u32| Entry { kind: Kind::Track, id: id.into(), title: title.into(), artist: artist.into(), duration: secs, ..Entry::default() };
    let found = vec![
        video("lyricAAAAA", "Get Lucky (Lyric Video)", "Daft Punk", 248),
        video("liveBBBBBB", "Get Lucky (Live)", "Daft Punk", 250),
        video("coverCCCCC", "Get Lucky", "Some Cover Band", 248),
        video("longDDDDDD", "Get Lucky", "Daft Punk", 900),
        video("plainEEEEE", "Get Lucky", "Daft Punk", 249),
        video("clipFFFFFF", "Get Lucky (Official Video) ft. Pharrell Williams", "Daft Punk", 250),
    ];
    assert_eq!(pick_clip(&song, &found).as_deref(), Some("clipFFFFFF"));
    assert_eq!(pick_clip(&song, &found[..4]), None);
    assert_eq!(pick_clip(&Played { title: String::new(), ..song }, &found), None);
}

#[test]
fn a_song_leads_to_its_clip_and_a_clip_to_itself() {
    let song = json!({"tabs": {"playlistPanelRenderer": {"contents": [{"playlistPanelVideoWrapperRenderer": {
        "primaryRenderer": {"playlistPanelVideoRenderer": {"videoId": "songAAAAAAA", "navigationEndpoint": {"watchEndpoint": {"watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_ATV"}}}}}},
        "counterpart": [{"counterpartRenderer": {"playlistPanelVideoRenderer": {"videoId": "clipBBBBBBB"}}}]}}]}}});
    assert_eq!(video_counterpart(&song).as_deref(), Some("clipBBBBBBB"));
    let alone = json!({"playlistPanelRenderer": {"contents": [{"playlistPanelVideoWrapperRenderer": {
        "primaryRenderer": {"playlistPanelVideoRenderer": {"videoId": "songAAAAAAA", "navigationEndpoint": {"watchEndpoint": {"watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_ATV"}}}}}}}}]}});
    assert_eq!(video_counterpart(&alone), None);
    let clip = json!({"playlistPanelRenderer": {"contents": [{"playlistPanelVideoRenderer": {"videoId": "clipBBBBBBB", "navigationEndpoint": {"watchEndpoint": {"watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_OMV"}}}}}}]}});
    assert_eq!(video_counterpart(&clip).as_deref(), Some("clipBBBBBBB"));
    let locker = json!({"playlistPanelRenderer": {"contents": [{"playlistPanelVideoRenderer": {"videoId": "locker11111", "navigationEndpoint": {"watchEndpoint": {"watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK"}}}}}}]}});
    assert_eq!(video_counterpart(&locker), None);
    assert_eq!(video_counterpart(&json!({})), None);
}

#[test]
fn lyrics_are_read_timed_or_plain() {
    let next = serde_json::json!({"tabs": [{"browseEndpoint": {"browseId": "MPTRt_x"}}, {"browseEndpoint": {"browseId": "MPLYt_abc"}}]});
    assert_eq!(lyrics_browse_id(&next).as_deref(), Some("MPLYt_abc"));
    assert_eq!(lyrics_browse_id(&serde_json::json!({"tabs": []})), None);

    let timed = serde_json::json!({"contents": {"timedLyricsModel": {"lyricsData": {
        "timedLyricsData": [
            {"lyricLine": "one", "cueRange": {"startTimeMilliseconds": "300", "endTimeMilliseconds": "900"}},
            {"lyricLine": "two ", "cueRange": {"startTimeMilliseconds": "900", "endTimeMilliseconds": "1500"}}],
        "sourceMessage": "Source: LyricFind"}}}});
    let l = lyrics_timed(&timed).unwrap();
    assert!(l.synced);
    assert_eq!(l.lines, vec![LyricLine { text: "one".into(), start_ms: Some(300) }, LyricLine { text: "two".into(), start_ms: Some(900) }]);
    assert_eq!(l.source.as_deref(), Some("Source: LyricFind"));
    assert!(lyrics_timed(&serde_json::json!({"contents": {}})).is_none());

    let plain = serde_json::json!({"musicDescriptionShelfRenderer": {"description": {"runs": [{"text": "a\r\n\r\nb"}]}, "footer": {"runs": [{"text": "Source : X"}]}}});
    let l = lyrics_plain(&plain).unwrap();
    assert!(!l.synced);
    assert_eq!(l.lines.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["a", "", "b"]);
    assert_eq!(l.source.as_deref(), Some("Source : X"));
    assert!(lyrics_plain(&serde_json::json!({"messageRenderer": {}})).is_none());
}

#[test]
fn sanitize_unicode_spaces_normalizes_all_special_spaces_and_strips_zwsp_bom() {
    let raw = "\u{FEFF}1\u{202F}506\u{00A0}titres\u{2009}•\u{200A}2\u{2007}h\u{2008}30\u{200B}";
    assert_eq!(sanitize_unicode_spaces(raw), "1 506 titres • 2 h 30");

    let mut entry = Entry::default();
    let runs = [
        artist_run("\u{00A0}YouTube\u{00A0}Charts\u{202F}", "UC_ytc"),
        album_run("\u{00A0}Top\u{202F}100\u{200B}\u{202F}", "MPREb_100"),
    ];
    credits(runs.iter(), &mut entry);
    assert_eq!(entry.artist, "YouTube Charts");
    assert_eq!(entry.artists[0].name, "YouTube Charts");
    assert_eq!(entry.album, "Top 100");

    let played_payload = json!({
        "playlistPanelRenderer": {
            "contents": [{
                "playlistPanelVideoRenderer": {
                    "videoId": "dQw4w9WgXcQ",
                    "title": { "runs": [{ "text": "Title\u{00A0}One" }] },
                    "longBylineText": { "runs": [{ "text": "Artist\u{202F}One" }] },
                    "lengthText": { "runs": [{ "text": "3:10\u{200B}" }] }
                }
            }]
        }
    });
    let pl = played(&played_payload).expect("played entry");
    assert_eq!(pl.title, "Title One");
    assert_eq!(pl.artist, "Artist One");
    assert_eq!(pl.seconds, 190);

    let timed = json!({
        "timedLyricsData": [
            { "lyricLine": "Hello\u{202F}world\u{00A0}\u{200B}", "cueRange": { "startTimeMilliseconds": "500" } }
        ],
        "sourceMessage": "Source:\u{00A0}LyricFind"
    });
    let lyrics = lyrics_timed(&timed).expect("timed lyrics");
    assert_eq!(lyrics.lines[0].text, "Hello world");
    assert_eq!(lyrics.source.as_deref(), Some("Source: LyricFind"));
}

#[test]
fn classify_with_clip_maps_olak_rd_se_to_playlist_and_strips_repeated_vl() {
    let make_card = |browse_id: &str| {
        json!({
            "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": "Item" }] },
                "navigationEndpoint": { "browseEndpoint": { "browseId": browse_id } }
            }
        })
    };

    let olak = two_row(&make_card("OLAK5uy_abc123")).expect("OLAK card");
    assert_eq!(olak.kind, Kind::Playlist);
    assert_eq!(olak.id, "OLAK5uy_abc123");

    let rd = two_row(&make_card("RDAMVMdQw4w9WgXcQ")).expect("RD card");
    assert_eq!(rd.kind, Kind::Playlist);
    assert_eq!(rd.id, "RDAMVMdQw4w9WgXcQ");

    let se = two_row(&make_card("SE")).expect("SE card");
    assert_eq!(se.kind, Kind::Playlist);
    assert_eq!(se.id, "SE");

    let double_vl = two_row(&make_card("VLVLPL123456")).expect("VLVLPL card");
    assert_eq!(double_vl.kind, Kind::Playlist);
    assert_eq!(double_vl.id, "PL123456");

    let vl_podcast = two_row(&make_card("VLMPSP123456")).expect("VLMPSP card");
    assert_eq!(vl_podcast.kind, Kind::Podcast);
    assert_eq!(vl_podcast.id, "MPSP123456");

    let repeated_vl_podcast = two_row(&make_card("VLVLMPSP888")).expect("VLVLMPSP card");
    assert_eq!(repeated_vl_podcast.kind, Kind::Podcast);
    assert_eq!(repeated_vl_podcast.id, "MPSP888");

    let vl_album = two_row(&make_card("VLMPREb_777")).expect("VLMPREb card");
    assert_eq!(vl_album.kind, Kind::Album);
    assert_eq!(vl_album.id, "MPREb_777");

    assert!(two_row(&make_card("VLVL")).is_none());
}

