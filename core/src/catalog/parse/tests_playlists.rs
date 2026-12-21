//! Unit tests for playlist sort orders, track count stats, fast continuations, podcast episodes,
//! and playlist item `setVideoId` extraction.

use serde_json::json;

use crate::catalog::model::Kind;

use super::navigation::parse_episode_duration;
use super::tests_items::song_row;
use super::*;

#[test]
fn suggestions_shelf_is_ignored_for_empty_playlists() {
    let empty_with_suggestions = json!({
        "contents": {
            "twoColumnBrowseResultsRenderer": {
                "secondaryContents": {
                    "sectionListRenderer": {
                        "contents": [
                            {
                                "musicShelfRenderer": {
                                    "title": {"runs": [{"text": "Suggestions"}]},
                                    "contents": [
                                        song_row("sug1", "Suggested Song 1"),
                                        song_row("sug2", "Suggested Song 2")
                                    ]
                                }
                            }
                        ]
                    }
                }
            }
        }
    });
    let p = page(&empty_with_suggestions);
    assert_eq!(p.tracks.len(), 0);
}

#[test]
fn stats_track_count_parses_multilingual_formats() {
    assert_eq!(parse_stats_track_count("14 titres"), Some(14));
    assert_eq!(parse_stats_track_count("756 titres • 45 heures"), Some(756));
    assert_eq!(parse_stats_track_count("1 234 titres"), Some(1234));
    assert_eq!(parse_stats_track_count("10 000 titres"), Some(10000));
    assert_eq!(parse_stats_track_count("14 songs"), Some(14));
    assert_eq!(parse_stats_track_count("756 songs • 45 hours"), Some(756));
    assert_eq!(parse_stats_track_count("1,500 songs"), Some(1500));
    assert_eq!(parse_stats_track_count("10,000 songs • 400 hours"), Some(10000));
    assert_eq!(parse_stats_track_count(""), None);
    assert_eq!(parse_stats_track_count("No tracks"), None);
}

#[test]
fn fast_continuation_extraction_works_for_both_formats() {
    // Format 1: continuationContents.musicPlaylistShelfContinuation
    let resp1 = json!({
        "continuationContents": {
            "musicPlaylistShelfContinuation": {
                "contents": [
                    song_row("track1", "First"),
                    song_row("track2", "Second")
                ],
                "continuations": [
                    {"nextContinuationData": {"continuation": "TOKEN_NEXT_1"}}
                ]
            }
        }
    });
    let mut tracks = Vec::new();
    let tok1 = extract_playlist_continuation_into(&resp1, &mut tracks);
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].id, "track1");
    assert_eq!(tracks[1].id, "track2");
    assert_eq!(tok1.as_deref(), Some("TOKEN_NEXT_1"));

    let mut ids = Vec::new();
    let tok1_ids = extract_playlist_continuation_ids_into(&resp1, &mut ids);
    assert_eq!(ids, vec!["track1", "track2"]);
    assert_eq!(tok1_ids.as_deref(), Some("TOKEN_NEXT_1"));

    // Format 2: onResponseReceivedActions.appendContinuationItemsAction.continuationItems
    let resp2 = json!({
        "onResponseReceivedActions": [{
            "appendContinuationItemsAction": {
                "continuationItems": [
                    song_row("track3", "Third"),
                    {"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": "TOKEN_NEXT_2"}}}}
                ]
            }
        }]
    });
    let tok2 = extract_playlist_continuation_into(&resp2, &mut tracks);
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[2].id, "track3");
    assert_eq!(tok2.as_deref(), Some("TOKEN_NEXT_2"));

    let tok2_ids = extract_playlist_continuation_ids_into(&resp2, &mut ids);
    assert_eq!(ids, vec!["track1", "track2", "track3"]);
    assert_eq!(tok2_ids.as_deref(), Some("TOKEN_NEXT_2"));
}

#[test]
fn playlist_order_detects_server_sort_orders() {
    // User playlist sorted newest-first on server (playlistVideoOrder: 1, e.g. Favorites Mix / My Playlist n°1)
    let newest_first_pl = json!({
        "contents": {
            "musicEditablePlaylistDetailHeaderRenderer": {
                "header": {
                    "musicResponsiveHeaderRenderer": {
                        "title": {"runs": [{"text": "Favorites Mix"}]}
                    }
                }
            },
            "musicPlaylistShelfRenderer": {
                "subHeader": {
                    "musicSideAlignedItemRenderer": {
                        "startItems": [{
                            "musicSortFilterButtonRenderer": {
                                "menu": {
                                    "sortFilterSubMenuRenderer": {
                                        "subMenuItems": [
                                            {
                                                "title": "Ordre manuel",
                                                "selected": false,
                                                "serviceEndpoint": {"playlistEditEndpoint": {"actions": [{"playlistVideoOrder": 0}]}}
                                            },
                                            {
                                                "title": "Les plus récents d'abord",
                                                "selected": true,
                                                "serviceEndpoint": {"playlistEditEndpoint": {"actions": [{"playlistVideoOrder": 1}]}}
                                            },
                                            {
                                                "title": "Les plus anciens d'abord",
                                                "selected": false,
                                                "serviceEndpoint": {"playlistEditEndpoint": {"actions": [{"playlistVideoOrder": 2}]}}
                                            }
                                        ]
                                    }
                                }
                            }
                        }]
                    }
                },
                "contents": []
            }
        }
    });
    assert_eq!(playlist_order(&newest_first_pl).as_deref(), Some("newest-first"));
    assert_eq!(page(&newest_first_pl).header.unwrap().order.as_deref(), Some("newest-first"));

    // User playlist in manual order (playlistVideoOrder: 0, e.g. My Playlist n°2)
    let manual_pl = json!({
        "contents": {
            "musicEditablePlaylistDetailHeaderRenderer": {
                "header": {
                    "musicResponsiveHeaderRenderer": {
                        "title": {"runs": [{"text": "My Playlist n°2"}]}
                    }
                }
            },
            "musicPlaylistShelfRenderer": {
                "subHeader": {
                    "sortFilterSubMenuRenderer": {
                        "subMenuItems": [
                            {
                                "title": "Ordre manuel",
                                "selected": true,
                                "serviceEndpoint": {"playlistEditEndpoint": {"actions": [{"playlistVideoOrder": 0}]}}
                            },
                            {
                                "title": "Les plus récents d'abord",
                                "selected": false,
                                "serviceEndpoint": {"playlistEditEndpoint": {"actions": [{"playlistVideoOrder": 1}]}}
                            }
                        ]
                    }
                },
                "contents": []
            }
        }
    });
    assert_eq!(playlist_order(&manual_pl).as_deref(), Some("oldest-first"));

    // User playlist in oldest-first order (playlistVideoOrder: 2)
    let oldest_pl = json!({
        "musicPlaylistShelfRenderer": {
            "subHeader": {
                "sortFilterSubMenuRenderer": {
                    "subMenuItems": [
                        {
                            "title": "Les plus anciens d'abord",
                            "selected": true,
                            "serviceEndpoint": {"playlistEditEndpoint": {"actions": [{"playlistVideoOrder": 2}]}}
                        }
                    ]
                }
            }
        }
    });
    assert_eq!(playlist_order(&oldest_pl).as_deref(), Some("oldest-first"));

    // Third-party/chart playlist using executeEntityCommand (e.g. Top 100 France)
    let chart_pl = json!({
        "musicPlaylistShelfRenderer": {
            "subHeader": {
                "sortFilterSubMenuRenderer": {
                    "subMenuItems": [
                        {
                            "title": "Par défaut",
                            "selected": true,
                            "navigationEndpoint": {"executeEntityCommand": {"commandEntityKey": "PLAYLIST_SORT_ORDER_MANUAL"}}
                        }
                    ]
                }
            }
        }
    });
    assert_eq!(playlist_order(&chart_pl).as_deref(), Some("newest-first"));

    // Liked Music (VLLM): musicPlaylistShelfRenderer without sortFilterSubMenuRenderer or editable header
    let liked_music = json!({
        "musicResponsiveHeaderRenderer": {"title": {"runs": [{"text": "Liked Music"}]}},
        "musicPlaylistShelfRenderer": {"contents": []}
    });
    assert_eq!(playlist_order(&liked_music).as_deref(), Some("newest-first"));

    // Album page (musicShelfRenderer, no musicPlaylistShelfRenderer): order is None
    let album_page = json!({
        "musicResponsiveHeaderRenderer": {"title": {"runs": [{"text": "Discovery"}]}},
        "musicShelfRenderer": {"contents": []}
    });
    assert_eq!(playlist_order(&album_page), None);
}

#[test]
fn podcast_shows_and_episodes() {
    assert_eq!(parse_episode_duration("48 min"), Some(2880));
    assert_eq!(parse_episode_duration("1 h 12 min"), Some(4320));
    assert_eq!(parse_episode_duration("1:05:30"), Some(3930));

    let show_page = json!({
        "header": {
            "musicDetailHeaderRenderer": {
                "title": {"runs": [{"text": "Ondes Nocturnes"}]},
                "subtitle": {"runs": [{"text": "Podcast"}, {"text": " • "}, {"text": "Seaow Studio"}]}
            }
        },
        "contents": {
            "singleColumnBrowseResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [
                                    {
                                        "musicShelfRenderer": {
                                            "contents": [
                                                {
                                                    "musicMultiRowListItemRenderer": {
                                                        "title": {
                                                            "runs": [{
                                                                "text": "Épisode 42 : L'Architecture du Son",
                                                                "navigationEndpoint": {
                                                                    "browseEndpoint": {
                                                                        "browseId": "MPEDabc123xyz99",
                                                                        "browseEndpointContextSupportedConfigs": {
                                                                            "browseEndpointContextMusicConfig": {
                                                                                "pageType": "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE"
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }]
                                                        },
                                                        "subtitle": {
                                                            "runs": [
                                                                {"text": "Il y a 2 jours"},
                                                                {"text": " • "},
                                                                {"text": "1 h 12 min"}
                                                            ]
                                                        },
                                                        "onTap": {
                                                            "watchEndpoint": {
                                                                "videoId": "abc123xyz99"
                                                            }
                                                        }
                                                    }
                                                }
                                            ]
                                        }
                                    },
                                    {
                                        "musicCarouselShelfRenderer": {
                                            "header": {
                                                "musicCarouselShelfBasicHeaderRenderer": {
                                                    "title": {"runs": [{"text": "Podcasts populaires"}]}
                                                }
                                            },
                                            "contents": [
                                                {
                                                    "musicTwoRowItemRenderer": {
                                                        "title": {"runs": [{"text": "Ondes Nocturnes"}]},
                                                        "subtitle": {"runs": [{"text": "Seaow Studio"}]},
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": {
                                                                "browseId": "MPSPPL1234567890",
                                                                "browseEndpointContextSupportedConfigs": {
                                                                    "browseEndpointContextMusicConfig": {
                                                                        "pageType": "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE"
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            ]
                                        }
                                    }
                                ]
                            }
                        }
                    }
                }]
            }
        }
    });

    let parsed = page(&show_page);
    assert_eq!(parsed.tracks.len(), 1);
    assert_eq!(parsed.tracks[0].kind, Kind::Episode);
    assert_eq!(parsed.tracks[0].id, "abc123xyz99");
    assert_eq!(parsed.tracks[0].title, "Épisode 42 : L'Architecture du Son");
    assert_eq!(parsed.tracks[0].duration, 4320);

    assert_eq!(parsed.shelves.len(), 1);
    assert_eq!(parsed.shelves[0].entries[0].kind, Kind::Podcast);
    assert_eq!(parsed.shelves[0].entries[0].id, "MPSPPL1234567890");
}

#[test]
fn podcast_continuation_and_playback_progress_duration_parse() {
    let cont_payload = json!({
        "continuationContents": {
            "musicShelfContinuation": {
                "contents": [
                    {
                        "musicMultiRowListItemRenderer": {
                            "title": {
                                "runs": [{
                                    "text": "Épisode 43 : Résonance",
                                    "navigationEndpoint": {
                                        "browseEndpoint": {
                                            "browseId": "MPEDdef456uvw00",
                                            "browseEndpointContextSupportedConfigs": {
                                                "browseEndpointContextMusicConfig": {
                                                    "pageType": "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE"
                                                }
                                            }
                                        }
                                    }
                                }]
                            },
                            "subtitle": {
                                "runs": [
                                    {"text": "79 k vues"},
                                    {"text": " • "},
                                    {"text": "il y a 3 j"}
                                ]
                            },
                            "playbackProgress": {
                                "musicPlaybackProgressRenderer": {
                                    "durationText": {
                                        "runs": [
                                            {"text": " • "},
                                            {"text": "1 h 26 min"}
                                        ]
                                    }
                                }
                            },
                            "onTap": {
                                "watchEndpoint": {
                                    "videoId": "def456uvw00",
                                    "watchEndpointMusicSupportedConfigs": {
                                        "watchEndpointMusicConfig": {
                                            "musicVideoType": "MUSIC_VIDEO_TYPE_PODCAST_EPISODE"
                                        }
                                    }
                                }
                            }
                        }
                    }
                ],
                "continuations": [
                    {
                        "nextContinuationData": {
                            "continuation": "NEXT_PODCAST_TOKEN"
                        }
                    }
                ]
            }
        }
    });

    let mut tracks = Vec::new();
    let next_tok = extract_playlist_continuation_into(&cont_payload, &mut tracks);
    assert_eq!(next_tok.as_deref(), Some("NEXT_PODCAST_TOKEN"));
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].kind, Kind::Episode);
    assert_eq!(tracks[0].id, "def456uvw00");
    assert_eq!(tracks[0].duration, 5160);

    let parsed_page = page(&cont_payload);
    assert_eq!(parsed_page.tracks.len(), 1);
    assert_eq!(parsed_page.tracks[0].duration, 5160);
    assert_eq!(parsed_page.continuation.as_deref(), Some("NEXT_PODCAST_TOKEN"));
}

#[test]
fn list_item_extracts_playlist_set_video_id_from_item_data_and_menu() {
    let with_item_data = json!({
        "musicResponsiveListItemRenderer": {
            "playlistItemData": {
                "videoId": "abc123def45",
                "playlistSetVideoId": "SETVID_ABC_001"
            },
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Mr. Know It All" }] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Teddy Swims" }] } } }
            ]
        }
    });
    let entry1 = list_item(&with_item_data, false).expect("entry1");
    assert_eq!(entry1.id, "abc123def45");
    assert_eq!(entry1.set_video_id.as_deref(), Some("SETVID_ABC_001"));

    let with_menu_fallback = json!({
        "musicResponsiveListItemRenderer": {
            "playlistItemData": {
                "videoId": "abc123def45"
            },
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Mr. Know It All" }] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Teddy Swims" }] } } }
            ],
            "menu": {
                "menuRenderer": {
                    "items": [
                        {
                            "menuServiceItemRenderer": {
                                "serviceEndpoint": {
                                    "playlistEditEndpoint": {
                                        "playlistId": "PLtest123",
                                        "actions": [
                                            {
                                                "action": "ACTION_REMOVE_VIDEO",
                                                "setVideoId": "MENU_SETVID_999",
                                                "removedVideoId": "abc123def45"
                                            }
                                        ]
                                    }
                                }
                            }
                        }
                    ]
                }
            }
        }
    });
    let entry2 = list_item(&with_menu_fallback, false).expect("entry2");
    assert_eq!(entry2.set_video_id.as_deref(), Some("MENU_SETVID_999"));
}

#[test]
fn playlist_panel_page_parses_direct_and_wrapped_video_renderers_with_counterpart_and_title() {
    let payload = json!({
        "contents": {
            "playlistPanelRenderer": {
                "title": { "runs": [{ "text": "Friday\u{00A0}Mix" }] },
                "shortBylineText": { "runs": [{ "text": "YouTube\u{00A0}Music" }] },
                "numItemsText": { "runs": [{ "text": "2\u{202F}titres" }] },
                "continuations": [{ "nextRadioContinuationData": { "continuation": "NEXT_ONLY_TOKEN" } }],
                "contents": [
                    {
                        "playlistPanelVideoRenderer": {
                            "videoId": "clipVideo001",
                            "playlistSetVideoId": "SET_001",
                            "title": { "runs": [{ "text": "Instant Crush" }] },
                            "longBylineText": {
                                "runs": [
                                    {
                                        "text": "Daft\u{00A0}Punk",
                                        "navigationEndpoint": {
                                            "browseEndpoint": {
                                                "browseId": "UC_daft",
                                                "browseEndpointContextSupportedConfigs": {
                                                    "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" }
                                                }
                                            }
                                        }
                                    },
                                    { "text": " \u{2022} " },
                                    {
                                        "text": "Random\u{202F}Access",
                                        "navigationEndpoint": {
                                            "browseEndpoint": {
                                                "browseId": "MPREb_ram",
                                                "browseEndpointContextSupportedConfigs": {
                                                    "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ALBUM" }
                                                }
                                            }
                                        }
                                    }
                                ]
                            },
                            "lengthText": { "runs": [{ "text": "5:37" }] },
                            "thumbnail": { "thumbnails": [{ "url": "https://img/ram", "width": 544 }] },
                            "badges": [{ "musicInlineBadgeRenderer": { "icon": { "iconType": "MUSIC_EXPLICIT_BADGE" } } }],
                            "navigationEndpoint": {
                                "watchEndpoint": {
                                    "videoId": "clipVideo001",
                                    "watchEndpointMusicSupportedConfigs": {
                                        "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_OMV" }
                                    }
                                }
                            }
                        }
                    },
                    {
                        "playlistPanelVideoWrapperRenderer": {
                            "primaryRenderer": {
                                "playlistPanelVideoRenderer": {
                                    "videoId": "atvTrack002",
                                    "title": { "runs": [{ "text": "Veridis Quo" }] },
                                    "shortBylineText": { "runs": [{ "text": "Daft Punk" }] },
                                    "lengthText": { "runs": [{ "text": "5:45" }] },
                                    "navigationEndpoint": {
                                        "watchEndpoint": {
                                            "videoId": "atvTrack002",
                                            "watchEndpointMusicSupportedConfigs": {
                                                "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" }
                                            }
                                        }
                                    }
                                }
                            },
                            "counterpart": [{
                                "counterpartRenderer": {
                                    "playlistPanelVideoRenderer": { "videoId": "clipForAtv2" }
                                }
                            }]
                        }
                    }
                ]
            }
        }
    });

    let p = playlist_panel_page(&payload);
    assert!(p.continuation.is_none(), "/next continuation tokens must never leak into Page.continuation");
    let hdr = p.header.as_ref().expect("named panel header");
    assert_eq!(hdr.title, "Friday Mix");
    assert_eq!(hdr.artist, "YouTube Music");
    assert_eq!(hdr.stats, "2 titres");
    assert_eq!(hdr.cover.as_deref(), Some("https://img/ram"));

    assert_eq!(p.tracks.len(), 2);
    assert_eq!(p.tracks[0].kind, Kind::Track);
    assert_eq!(p.tracks[0].artist, "Daft Punk");
    assert_eq!(p.tracks[0].album, "Random Access");
    assert_eq!(p.tracks[0].duration, 337);
    assert!(p.tracks[0].explicit);
    assert!(p.tracks[0].has_video_clip);
    assert_eq!(p.tracks[0].set_video_id.as_deref(), Some("SET_001"));

    assert_eq!(p.tracks[1].id, "atvTrack002");
    assert_eq!(p.tracks[1].artist, "Daft Punk");
    assert_eq!(p.tracks[1].duration, 345);
    assert!(p.tracks[1].has_video_clip);
}

#[test]
fn playlist_panel_page_handles_untitled_mix_panel_and_sanitizes_spaces() {
    let untitled = json!({
        "playlistPanelRenderer": {
            "contents": [{
                "playlistPanelVideoRenderer": {
                    "videoId": "mixTrack001",
                    "title": { "runs": [{ "text": "1\u{202F}000\u{00A0}Miles\u{200B}" }] },
                    "shortBylineText": { "runs": [{ "text": "Artist\u{2009}Name" }] },
                    "lengthText": { "runs": [{ "text": "3:12" }] }
                }
            }]
        }
    });

    let p = playlist_panel_page(&untitled);
    assert!(p.header.is_none());
    assert!(p.continuation.is_none());
    assert_eq!(p.tracks.len(), 1);
    assert_eq!(p.tracks[0].title, "1 000 Miles");
    assert_eq!(p.tracks[0].artist, "Artist Name");
}

