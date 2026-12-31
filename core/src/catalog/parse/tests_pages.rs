//! Unit tests for browse pages, headers, grids, continuations, and listening history shelves.

use serde_json::json;

use crate::catalog::model::Page;

use super::browse::header;
use super::tests_items::{artist_run, song_row};
use super::*;

#[test]
fn album_page_has_header_tracks_and_shelves() {
    let response = json!({"contents": {"x": [
        {"musicResponsiveHeaderRenderer": {
            "title": {"runs": [{"text": "Discovery"}]},
            "subtitle": {"runs": [{"text": "Album"}, {"text": " \u{2022} "}, {"text": "2001"}]},
            "straplineTextOne": {"runs": [artist_run("Daft Punk", "UC1")]},
            "secondSubtitle": {"runs": [{"text": "14 titres"}]},
            "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://img/c", "width": 544}]}}},
            "description": {"musicDescriptionShelfRenderer": {"description": {"runs": [{"text": "About"}]}}}}},
        {"musicShelfRenderer": {"contents": [song_row("vid1", "One More Time"), {"somethingElse": {}}]}},
        {"musicCarouselShelfRenderer": {
            "header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"runs": [{"text": "Autres versions"}]}}},
            "contents": [{"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Alive"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "MPREb_2", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ALBUM"}}}},
                "subtitle": {"runs": [{"text": "1997"}]}}}]}},
        {"nextContinuationData": {"continuation": "TOKEN"}}
    ]}});
    let p = page(&response);
    let h = p.header.unwrap();
    assert_eq!((h.title.as_str(), h.artist.as_str(), h.stats.as_str(), h.description.as_str()), ("Discovery", "Daft Punk", "14 titres", "About"));
    assert_eq!(h.cover.as_deref(), Some("https://img/c"));
    assert_eq!(p.tracks.len(), 1);
    assert_eq!(p.shelves.len(), 1);
    assert_eq!((p.shelves[0].title.as_str(), p.shelves[0].entries[0].id.as_str()), ("Autres versions", "MPREb_2"));
    assert_eq!(p.continuation.as_deref(), Some("TOKEN"));
}

#[test]
fn a_play_count_never_stands_in_for_the_artist_on_an_artists_page() {
    let song = |video: &str, second: &str| json!({"musicResponsiveListItemRenderer": {"flexColumns": [
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Know My Name", "navigationEndpoint": {"watchEndpoint": {"videoId": video}}}]}}},
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": second}]}}}]}});
    let response = json!({"contents": {"x": [
        {"musicImmersiveHeaderRenderer": {"title": {"runs": [{"text": "Coco Jones"}]}}},
        {"musicShelfRenderer": {"contents": [song("v1", "259 k lectures")]}},
        {"musicCarouselShelfRenderer": {"contents": [
            {"musicResponsiveListItemRenderer": song("v2", "1,2 M views")["musicResponsiveListItemRenderer"].clone()},
            {"musicResponsiveListItemRenderer": song("v3", "2024")["musicResponsiveListItemRenderer"].clone()}]}}
    ]}});
    let p = page(&response);
    assert_eq!((p.tracks[0].artist.as_str(), p.tracks[0].subtitle.as_str()), ("Coco Jones", "Coco Jones"));
    assert_eq!(p.shelves[0].entries[0].artist, "Coco Jones");
    assert_eq!(p.shelves[0].entries[1].artist, "2024", "an ambiguous numeric credit is preserved, not replaced with the page owner");
    assert!(is_stat("259 k lectures") && is_stat("52 M views") && !is_stat("4:02") && !is_stat("2001"));
}

#[test]
fn album_tracks_with_compact_english_play_counts_credit_the_album_artist() {
    let track_row = |video: &str, title: &str, second: &str| json!({"musicResponsiveListItemRenderer": {"flexColumns": [
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": title, "navigationEndpoint": {"watchEndpoint": {"videoId": video}}}]}}},
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": second}]}}}
    ]}});
    let featured_row = json!({"musicResponsiveListItemRenderer": {"flexColumns": [
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Smile", "navigationEndpoint": {"watchEndpoint": {"videoId": "v_feat"}}}]}}},
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
            {"text": "Masayoshi Soken", "navigationEndpoint": {"browseEndpoint": {"browseId": "UC_soken", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}},
            {"text": " & "},
            {"text": "Amanda Achen", "navigationEndpoint": {"browseEndpoint": {"browseId": "UC_amanda", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}}
        ]}}},
        {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "463K plays"}]}}}
    ]}});
    let response = json!({"contents": {"x": [
        {"musicResponsiveHeaderRenderer": {
            "title": {"runs": [{"text": "DAWNTRAIL: FINAL FANTASY XIV Original Soundtrack"}]},
            "straplineTextOne": {"runs": [{"text": "Masayoshi Soken", "navigationEndpoint": {"browseEndpoint": {"browseId": "UC_soken", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}}]}
        }},
        {"musicShelfRenderer": {"contents": [
            track_row("v1", "Dawntrail", "1.8M plays"),
            track_row("v2", "Taco Delight", "34K plays"),
            track_row("v3", "Prelude", "<1K plays"),
            track_row("v4", "Rare", "1 play"),
            track_row("v5", "French", "1,8M de lectures"),
            track_row("v6", "WithDuration", "25K plays • 5:34"),
            featured_row
        ]}}
    ]}});
    let p = page(&response);
    assert_eq!(p.tracks.len(), 7);
    for tr in &p.tracks[..6] {
        assert_eq!(tr.artist, "Masayoshi Soken", "track '{}' must credit album artist instead of play count", tr.title);
        assert_eq!(tr.artist_id.as_deref(), Some("UC_soken"));
        assert_eq!(tr.subtitle, "Masayoshi Soken");
    }
    assert_eq!(p.tracks[6].artist, "Masayoshi Soken, Amanda Achen");
    assert_eq!(p.tracks[6].artists.len(), 2);

    for stat in [
        "1.8M plays",
        "25K plays",
        "463K plays",
        "1.2B views",
        "<1K plays",
        "< 1K plays",
        "10M+ plays",
        "1,8M de lectures",
        "1,5 M d'abonnés",
        "1.5M monthly listeners",
        "850 plays",
        "1 play",
        "1 200 lectures",
    ] {
        assert!(is_stat(stat), "expected stat: {stat}");
    }
    for artist in ["50 Cent", "2 Chainz", "100 gecs", "1K Phew", "10cc", "21 Savage", "3 Doors Down", "1991", "2024", "4:02"] {
        assert!(!is_stat(artist), "must not classify artist/non-stat as stat: {artist}");
    }
}

#[test]
fn continuation_items_are_read_too() {
    let response = json!({"onResponseReceivedActions": [{"appendContinuationItemsAction": {"continuationItems": [
        song_row("vid9", "Later"),
        {"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": "NEXT"}}}}]}}]});
    let p = page(&response);
    assert_eq!(p.tracks.len(), 1);
    assert_eq!(p.continuation.as_deref(), Some("NEXT"));
}

#[test]
fn history_has_one_shelf_per_period() {
    let response = json!({"contents": [
        {"musicShelfRenderer": {"title": {"runs": [{"text": "Today"}]}, "contents": [song_row("v1", "One"), song_row("v2", "Two")]}},
        {"musicShelfRenderer": {"title": {"runs": [{"text": "Yesterday"}]}, "contents": [song_row("v3", "Three")]}}]});
    let p = history(&response);
    assert_eq!(p.shelves.len(), 2);
    assert_eq!((p.shelves[0].title.as_str(), p.shelves[0].entries.len()), ("Today", 2));
    assert_eq!(p.shelves[1].entries[0].id, "v3");
}

#[test]
fn history_supports_item_section_and_carousel_shelves() {
    let response = json!({"contents": [
        // Shelf 1: direct itemSectionRenderer
        {"itemSectionRenderer": {
            "header": {"itemSectionHeaderRenderer": {"title": {"runs": [{"text": "Today"}]}}},
            "contents": [song_row("v1", "Track 1"), song_row("v2", "Track 2")]
        }},
        // Shelf 2: itemSectionRenderer wrapping musicShelfRenderer
        {"itemSectionRenderer": {
            "header": {"itemSectionHeaderRenderer": {"title": {"simpleText": "Yesterday"}}},
            "contents": [{"musicShelfRenderer": {"contents": [song_row("v3", "Track 3")]}}]
        }},
        // Shelf 3: musicCarouselShelfRenderer
        {"musicCarouselShelfRenderer": {
            "header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"runs": [{"text": "Last Week"}]}}},
            "contents": [song_row("v4", "Track 4")]
        }}
    ]});
    let p = history(&response);
    assert_eq!(p.shelves.len(), 3);
    assert_eq!(p.shelves[0].title, "Today");
    assert_eq!(p.shelves[0].entries.len(), 2);
    assert_eq!(p.shelves[0].entries[0].id, "v1");
    assert_eq!(p.shelves[1].title, "Yesterday");
    assert_eq!(p.shelves[1].entries.len(), 1);
    assert_eq!(p.shelves[1].entries[0].id, "v3");
    assert_eq!(p.shelves[2].title, "Last Week");
    assert_eq!(p.shelves[2].entries.len(), 1);
    assert_eq!(p.shelves[2].entries[0].id, "v4");
}

#[test]
fn history_empty_or_paused_returns_empty_shelves() {
    let paused_response = json!({
        "contents": {
            "sectionListRenderer": {
                "contents": [{
                    "itemSectionRenderer": {
                        "contents": [{
                            "messageRenderer": {
                                "text": {"runs": [{"text": "History is paused."}]}
                            }
                        }]
                    }
                }]
            }
        }
    });
    let p = history(&paused_response);
    assert!(p.shelves.is_empty());
    assert!(p.tracks.is_empty());
    assert_eq!(p, Page::default());
}

#[test]
fn a_grid_is_a_shelf_too() {
    let response = json!({"contents": [{"gridRenderer": {
        "header": {"gridHeaderRenderer": {"title": {"runs": [{"text": "New"}]}}},
        "items": [{"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Alive", "navigationEndpoint": {"browseEndpoint": {"browseId": "MPREb_1",
            "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ALBUM"}}}}}]}}}]}}]});
    let p = page(&response);
    assert_eq!(p.shelves.len(), 1);
    assert_eq!(p.shelves[0].title, "New");
    assert_eq!(p.shelves[0].entries[0].id, "MPREb_1");
}

#[test]
fn the_next_part_of_a_grid_is_read() {
    let item = |id: &str| json!({"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "List", "navigationEndpoint": {"browseEndpoint": {"browseId": id,
        "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_PLAYLIST"}}}}}]}}});
    let response = json!({"continuationContents": {"gridContinuation": {"items": [item("VLPL1"), item("VLPL2")],
        "continuations": [{"nextContinuationData": {"continuation": "MORE"}}]}}});
    let p = page(&response);
    assert_eq!(p.shelves.len(), 1);
    assert_eq!(p.shelves[0].entries.len(), 2);
    assert_eq!(p.continuation.as_deref(), Some("MORE"));
}

#[test]
fn the_page_shape_holds_no_content() {
    let shape = page_shape(&json!({"contents": {"messageRenderer": {"text": {"runs": [{"text": "private words"}]}}}}));
    assert!(shape.contains("messageRenderer"));
    assert!(!shape.contains("private"));
}

#[test]
fn header_extracts_album_audio_playlist_library_and_artist_subscription_state() {
    let album_page = json!({
        "contents": {
            "twoColumnBrowseResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [{
                                    "musicResponsiveHeaderRenderer": {
                                        "title": { "runs": [{ "text": "Random Access Memories" }] },
                                        "buttons": [
                                            {
                                                "musicPlayButtonRenderer": {
                                                    "playNavigationEndpoint": {
                                                        "watchPlaylistEndpoint": { "playlistId": "OLAK5uy_k123456" }
                                                    }
                                                }
                                            },
                                            {
                                                "toggleButtonRenderer": {
                                                    "isToggled": true,
                                                    "defaultIcon": { "iconType": "LIBRARY_ADD" },
                                                    "defaultServiceEndpoint": {
                                                        "likeEndpoint": {
                                                            "status": "LIKE",
                                                            "target": { "playlistId": "OLAK5uy_k123456" }
                                                        }
                                                    }
                                                }
                                            }
                                        ]
                                    }
                                }]
                            }
                        }
                    }
                }]
            }
        }
    });
    let h_album = header(&album_page).expect("album header");
    assert_eq!(h_album.audio_playlist_id.as_deref(), Some("OLAK5uy_k123456"));
    assert_eq!(h_album.in_library, Some(true));
    assert_eq!(h_album.subscribed, None);

    let artist_page = json!({
        "header": {
            "musicImmersiveHeaderRenderer": {
                "title": { "runs": [{ "text": "Daft Punk" }] },
                "subscriptionButton": {
                    "subscribeButtonRenderer": {
                        "subscribed": true,
                        "channelId": "UC_kRDKYrUlrbtrSiyu5Tflg"
                    }
                }
            }
        }
    });
    let h_artist = header(&artist_page).expect("artist header");
    assert_eq!(h_artist.subscribed, Some(true));
    assert_eq!(h_artist.in_library, None);
}

#[test]
fn header_extracts_plain_strapline_creator_and_ignores_generic_labels() {
    let own_playlist = json!({
        "header": {
            "musicResponsiveHeaderRenderer": {
                "title": { "runs": [{ "text": "My Playlist n°3" }] },
                "subtitle": { "runs": [{ "text": "Playlist" }, { "text": " • " }, { "text": "Privée" }] },
                "straplineTextOne": { "runs": [{ "text": "Aurélien" }] },
                "secondSubtitle": { "runs": [{ "text": "205 titres" }] }
            }
        }
    });
    let h_own = header(&own_playlist).expect("own playlist header");
    assert_eq!(h_own.artist, "Aurélien");
    assert_eq!(h_own.stats, "205 titres");

    let generic_strapline = json!({
        "header": {
            "musicResponsiveHeaderRenderer": {
                "title": { "runs": [{ "text": "Mix" }] },
                "straplineTextOne": { "runs": [{ "text": "Playlist" }] }
            }
        }
    });
    let h_generic = header(&generic_strapline).expect("generic header");
    assert_eq!(h_generic.artist, "");
}

#[test]
fn header_parses_editable_playlist_edit_header_fallback() {
    let edit_only = json!({
        "header": {
            "musicEditablePlaylistDetailHeaderRenderer": {
                "editHeader": {
                    "musicPlaylistEditHeaderRenderer": {
                        "editTitle": { "runs": [{ "text": "Late Night\u{00A0}Drive" }] },
                        "editDescription": { "runs": [{ "text": "Synthwave picks" }] }
                    }
                }
            }
        }
    });
    let h1 = header(&edit_only).expect("editHeader-only playlist header");
    assert_eq!(h1.title, "Late Night Drive");
    assert_eq!(h1.description, "Synthwave picks");
    assert_eq!(h1.order.as_deref(), Some("oldest-first"));

    let empty_inner_with_edit = json!({
        "header": {
            "musicEditablePlaylistDetailHeaderRenderer": {
                "header": {
                    "musicResponsiveHeaderRenderer": {
                        "title": { "runs": [] },
                        "secondSubtitle": { "runs": [{ "text": "12 titres" }] }
                    }
                },
                "editHeader": {
                    "musicPlaylistEditHeaderRenderer": {
                        "title": { "runs": [{ "text": "Backfilled Title" }] },
                        "description": { "runs": [{ "text": "Backfilled Desc" }] }
                    }
                }
            }
        }
    });
    let h2 = header(&empty_inner_with_edit).expect("backfilled editable header");
    assert_eq!(h2.title, "Backfilled Title");
    assert_eq!(h2.description, "Backfilled Desc");
    assert_eq!(h2.stats, "12 titres");

    let placeholder_edit = json!({
        "header": {
            "musicEditablePlaylistDetailHeaderRenderer": {
                "header": {
                    "musicResponsiveHeaderRenderer": {
                        "title": { "runs": [{ "text": "Ma Playlist" }] }
                    }
                },
                "editHeader": {
                    "musicPlaylistEditHeaderRenderer": {
                        "editDescription": { "runs": [{ "text": "Ajouter une description" }] }
                    }
                }
            }
        }
    });
    let h3 = header(&placeholder_edit).expect("placeholder edit header");
    assert_eq!(h3.title, "Ma Playlist");
    assert_eq!(h3.description, "");
}

#[test]
fn header_parses_music_header_renderer() {
    let payload = json!({
        "header": {
            "musicHeaderRenderer": {
                "title": { "runs": [{ "text": "Charts\u{202F}France" }] }
            }
        }
    });
    let h = header(&payload).expect("musicHeaderRenderer");
    assert_eq!(h.title, "Charts France");
}

#[test]
fn header_parses_page_header_view_model_with_dynamic_text_and_sources() {
    let payload = json!({
        "header": {
            "pageHeaderRenderer": {
                "pageTitle": "Fallback Page Title",
                "content": {
                    "pageHeaderViewModel": {
                        "title": {
                            "dynamicTextViewModel": {
                                "text": { "content": "Espresso\u{202F}Sessions" }
                            }
                        },
                        "description": {
                            "descriptionPreviewViewModel": {
                                "description": { "content": "Calm\u{00A0}focus beats" }
                            }
                        },
                        "metadata": {
                            "contentMetadataViewModel": {
                                "metadataRows": [
                                    { "metadataParts": [{ "text": { "content": "Playlist" } }, { "text": { "content": "1\u{202F}506 titres" } }] }
                                ]
                            }
                        },
                        "heroImage": {
                            "contentPreviewImageViewModel": {
                                "image": {
                                    "sources": [
                                        { "url": "https://img/small", "width": 200 },
                                        { "url": "https://img/large", "width": 1200 }
                                    ]
                                }
                            }
                        }
                    }
                }
            }
        }
    });
    let h = header(&payload).expect("pageHeaderViewModel header");
    assert_eq!(h.title, "Espresso Sessions");
    assert_eq!(h.description, "Calm focus beats");
    assert_eq!(h.subtitle, "Playlist \u{2022} 1 506 titres");
    assert_eq!(h.cover.as_deref(), Some("https://img/large"));
}

#[test]
fn header_parses_microformat_strips_suffix_and_ignores_noindex_stub() {
    let valid = json!({
        "microformat": {
            "microformatDataRenderer": {
                "title": "Chill Beats - YouTube Music",
                "description": "Playlist \u{2022} YouTube\u{00A0}Charts",
                "thumbnail": {
                    "thumbnails": [
                        { "url": "https://img/mf", "width": 1200, "height": 1200 }
                    ]
                }
            }
        }
    });
    let h = header(&valid).expect("microformat header");
    assert_eq!(h.title, "Chill Beats");
    assert_eq!(h.description, "Playlist \u{2022} YouTube Charts");
    assert_eq!(h.cover.as_deref(), Some("https://img/mf"));

    let noindex_stub = json!({
        "microformat": { "microformatDataRenderer": { "noindex": true } }
    });
    assert!(header(&noindex_stub).is_none());

    let generic_title = json!({
        "microformat": { "microformatDataRenderer": { "title": "YouTube Music" } }
    });
    assert!(header(&generic_title).is_none());

    for broken_stub in [
        "   - YouTube Music",
        " - YouTube Music",
        "- YouTube Music",
        "\u{00A0}- YouTube Music",
        " – YouTube Music",
        " — YouTube Music",
        "--- - YouTube Music",
    ] {
        let payload = json!({
            "microformat": { "microformatDataRenderer": { "title": broken_stub } }
        });
        assert!(
            header(&payload).is_none(),
            "microformat title {broken_stub:?} must return None"
        );
    }
}

#[test]
fn header_plain_author_sanitizes_unicode_spaces_and_falls_back_on_zwsp_strapline() {
    let payload = json!({
        "header": {
            "musicResponsiveHeaderRenderer": {
                "title": { "runs": [{ "text": "Top 100" }] },
                "straplineTextOne": { "runs": [{ "text": "\u{200B}\u{FEFF} " }] },
                "facepile": {
                    "avatarStackViewModel": {
                        "text": { "content": "YouTube\u{00A0}Charts" }
                    }
                },
                "secondSubtitle": { "runs": [{ "text": "1\u{202F}506\u{00A0}titres" }] }
            }
        }
    });
    let h = header(&payload).expect("header with facepile fallback");
    assert_eq!(h.artist, "YouTube Charts");
    assert_eq!(h.stats, "1 506 titres");
}

#[test]
fn header_page_header_view_model_falls_back_to_page_title_on_missing_or_blank_dynamic_content() {
    for title_obj in [
        json!({ "dynamicTextViewModel": { "text": {} } }),
        json!({ "dynamicTextViewModel": { "text": { "content": " \u{200B}\u{00A0} " } } }),
    ] {
        let payload = json!({
            "header": {
                "pageHeaderRenderer": {
                    "pageTitle": "Fallback\u{202F}Title",
                    "content": {
                        "pageHeaderViewModel": {
                            "title": title_obj
                        }
                    }
                }
            }
        });
        let h = header(&payload).expect("must fall back to renderer.pageTitle");
        assert_eq!(h.title, "Fallback Title");
    }
}

#[test]
fn artist_header_extracts_about_shelf_description_and_monthly_listeners() {
    let payload = json!({
        "header": {
            "musicImmersiveHeaderRenderer": {
                "title": { "runs": [{ "text": "Temper City" }] },
                "monthlyListenerCount": { "runs": [{ "text": "106 M auditeurs/mois" }] },
                "subscriptionButton": {
                    "subscribeButtonRenderer": {
                        "subscribed": false,
                        "longSubscriberCountText": { "runs": [{ "text": "420 k abonnés" }] }
                    }
                }
            }
        },
        "contents": {
            "singleColumnBrowseResultsRenderer": {
                "tabs": [{
                    "tabRenderer": {
                        "content": {
                            "sectionListRenderer": {
                                "contents": [{
                                    "musicDescriptionShelfRenderer": {
                                        "description": { "runs": [{ "text": "Trio électronique de Melbourne." }] }
                                    }
                                }]
                            }
                        }
                    }
                }]
            }
        }
    });
    let h = header(&payload).expect("artist header");
    assert_eq!(h.title, "Temper City");
    assert_eq!(h.stats, "106 M auditeurs/mois");
    assert_eq!(h.description, "Trio électronique de Melbourne.");
}

