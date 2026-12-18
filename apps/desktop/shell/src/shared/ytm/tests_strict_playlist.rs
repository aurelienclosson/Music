//! Unit tests for playlist update validation, InnerTube endpoint allowlist enforcement, and
//! fail-closed strict playlist snapshot parsing/chaining.

use std::collections::HashSet;

use serde_json::{json, Value};

use super::browse::{validate_innertube_request, MAX_INNERTUBE_BODY_BYTES};
use super::model::{Entry, Kind};
use super::playlist_loader::{PLAYLIST_MAX_TRACKS, PLAYLIST_TRACKS_MAX_PAGES};
use super::strict_snapshot::{
    strict_first_playlist, strict_playlist_continuation, strict_snapshot_context,
    StrictPlaylistBatch, StrictPlaylistChain,
};
use super::playlists::{
    build_add_playlist_action, build_playlist_update_actions, dedupe_batch_video_ids,
};

#[test]
fn playlist_update_builds_valid_innertube_actions() {
    let actions = build_playlist_update_actions("PLabc123", Some("  Chill Vibes  "), Some("Late night synth"))
        .expect("valid playlist update");
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0], json!({"action": "ACTION_SET_PLAYLIST_NAME", "playlistName": "Chill Vibes"}));
    assert_eq!(actions[1], json!({"action": "ACTION_SET_PLAYLIST_DESCRIPTION", "playlistDescription": "Late night synth"}));

    let rename_only = build_playlist_update_actions("PLabc123", Some("Renamed"), None).expect("rename only");
    assert_eq!(rename_only.len(), 1);
    assert_eq!(rename_only[0]["action"], "ACTION_SET_PLAYLIST_NAME");

    let noop = build_playlist_update_actions("PLabc123", None, None).expect("empty update");
    assert!(noop.is_empty());
}

#[test]
fn playlist_update_rejects_invalid_targets_and_inputs() {
    for bad_id in ["", "LM", "SE", "RDCLAK5uy_test", "MPSPtest", "../bad"] {
        assert_eq!(build_playlist_update_actions(bad_id, Some("Title"), None), Err("invalid id".into()), "id={bad_id}");
    }
    assert_eq!(build_playlist_update_actions("PLabc123", Some("   "), None), Err("invalid title".into()));
    assert_eq!(build_playlist_update_actions("PLabc123", Some(&"a".repeat(151)), None), Err("invalid title".into()));
    assert_eq!(build_playlist_update_actions("PLabc123", None, Some(&"a".repeat(5001))), Err("invalid description".into()));
}

#[test]
fn add_playlist_action_uses_dedupe_skip_only_when_duplicates_explicitly_allowed() {
    let unique = build_add_playlist_action("dQw4w9WgXcQ", false);
    assert_eq!(unique["action"], "ACTION_ADD_VIDEO");
    assert_eq!(unique["addedVideoId"], "dQw4w9WgXcQ");
    assert!(
        unique.get("dedupeOption").is_none(),
        "Default add MUST omit dedupeOption so YouTube rejects duplicates (DEDUPE_OPTION_SKIP allows duplicates)"
    );

    let allow_dup = build_add_playlist_action("dQw4w9WgXcQ", true);
    assert_eq!(allow_dup["action"], "ACTION_ADD_VIDEO");
    assert_eq!(allow_dup["addedVideoId"], "dQw4w9WgXcQ");
    assert_eq!(allow_dup["dedupeOption"], "DEDUPE_OPTION_SKIP");

    let existing: HashSet<String> = ["already_in".to_owned()].into_iter().collect();
    let deduped = dedupe_batch_video_ids(
        vec!["a1".into(), "already_in".into(), "a1".into(), "b2".into(), "bad id".into(), "b2".into()],
        &existing,
    );
    assert_eq!(deduped, vec!["a1".to_owned(), "b2".to_owned()]);
}

#[test]
fn innertube_bridge_enforces_endpoint_allowlist_and_body_bounds() {
    assert!(validate_innertube_request("browse/edit_playlist", &json!({"playlistId": "PL1"})).is_ok());
    assert!(validate_innertube_request("subscription/subscribe", &json!({"channelIds": ["UC1"]})).is_ok());
    for bad in ["", "browse?foo=1", "../admin", "https://evil.test/x", "account/delete", "browse#frag"] {
        assert!(validate_innertube_request(bad, &json!({})).is_err(), "endpoint must be rejected: {bad}");
    }
    assert!(validate_innertube_request("browse", &json!([1, 2, 3])).is_err());
    assert!(validate_innertube_request("browse", &json!("string")).is_err());
    let huge = json!({"payload": "x".repeat(MAX_INNERTUBE_BODY_BYTES + 16)});
    assert!(validate_innertube_request("browse", &huge).is_err());
}

fn track(id: &str) -> Value {
    json!({"musicResponsiveListItemRenderer": {
        "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{
            "text": "Track", "navigationEndpoint": {"watchEndpoint": {"videoId": id}}
        }]}}}]
    }})
}

fn marker(token: Value) -> Value {
    json!({"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": token}}}})
}

fn first(shelf: Value) -> Value {
    json!({
        "header": {"musicDetailHeaderRenderer": {"title": {"runs": [{"text": "Downloaded playlist"}]}}},
        "contents": {"twoColumnBrowseResultsRenderer": {
            "secondaryContents": {"sectionListRenderer": {"contents": [{"musicPlaylistShelfRenderer": shelf}]}}
        }}
    })
}

fn continuation(rows: Vec<Value>, token: Option<&str>) -> Value {
    let mut shelf = json!({"contents": rows});
    if let Some(token) = token {
        shelf["continuations"] = json!([{"nextContinuationData": {"continuation": token}}]);
    }
    json!({"continuationContents": {"musicPlaylistShelfContinuation": shelf}})
}

fn batch(count: usize, next: Option<&str>) -> StrictPlaylistBatch {
    StrictPlaylistBatch {
        tracks: (0..count).map(|_| Entry { kind: Kind::Track, id: "song".into(), ..Default::default() }).collect(),
        next: next.map(str::to_owned),
    }
}

#[test]
fn a_complete_chain_preserves_duplicate_occurrences() {
    let response = first(json!({"playlistId": "PLsample", "contents": [track("same"), marker(json!("NEXT"))]}));
    let (page, initial) = strict_first_playlist(&response, "PLsample").unwrap();
    assert_eq!(page.header.unwrap().title, "Downloaded playlist");
    assert!(page.tracks.is_empty());
    let mut chain = StrictPlaylistChain::default();
    chain.append(initial).unwrap();
    chain.append(strict_playlist_continuation(&continuation(vec![track("same")], None), "PLsample").unwrap()).unwrap();
    let tracks = chain.finish(Some(2)).unwrap();
    assert_eq!(tracks.iter().map(|entry| entry.id.as_str()).collect::<Vec<_>>(), ["same", "same"]);
}

#[test]
fn an_empty_playlist_requires_a_recognized_list_and_header() {
    let (_, empty) = strict_first_playlist(&first(json!({"contents": []})), "PLsample").unwrap();
    let mut chain = StrictPlaylistChain::default();
    chain.append(empty).unwrap();
    assert!(chain.finish(Some(0)).unwrap().is_empty());
    for invalid in [
        json!({}), json!(null),
        json!({"header": {"musicDetailHeaderRenderer": {"title": {"simpleText": "Header only"}}}}),
        json!({"musicPlaylistShelfRenderer": {"contents": []}}),
        first(json!({})), first(json!({"contents": null})), first(json!({"contents": {}})),
        first(json!({"playlistId": "PLother", "contents": []})),
    ] {
        assert!(strict_first_playlist(&invalid, "PLsample").is_err(), "{invalid}");
    }
}

#[test]
fn unrelated_shelves_and_ambiguous_playlist_lists_are_rejected() {
    let mut unrelated = first(json!({"contents": []}));
    unrelated["contents"] = json!({"sectionListRenderer": {"contents": [{"musicShelfRenderer": {
        "title": {"simpleText": "Recommended"}, "contents": [track("suggestion")]
    }}]}});
    assert!(strict_first_playlist(&unrelated, "PLsample").is_err());
    let mut ambiguous = first(json!({"contents": []}));
    ambiguous["musicPlaylistShelfRenderer"] = json!({"contents": []});
    assert!(strict_first_playlist(&ambiguous, "PLsample").is_err());
}

#[test]
fn first_page_supports_single_column_browse_and_shelf_tokens() {
    let mut response = first(json!({"contents": []}));
    response["contents"] = json!({"singleColumnBrowseResultsRenderer": {"tabs": [{"tabRenderer": {"content": {
        "sectionListRenderer": {"contents": [{"musicPlaylistShelfRenderer": {
            "playlistId": "VLPLsample", "contents": [track("one")],
            "continuations": [{"nextContinuationData": {"continuation": "NEXT"}}]
        }}]}
    }}}]}});
    let (_, initial) = strict_first_playlist(&response, "PLsample").unwrap();
    assert_eq!(initial.next.as_deref(), Some("NEXT"));
    assert_eq!(initial.tracks.len(), 1);
}

#[test]
fn http_success_errors_and_signed_out_answers_are_rejected() {
    for (key, value) in [
        ("error", json!({"code": 403})), ("alerts", json!([{"alertRenderer": {"type": "ERROR"}}])),
        ("responseContext", json!({"mainAppWebResponseContext": {"loggedOut": true}})),
    ] {
        let mut response = first(json!({"contents": []}));
        response[key] = value;
        assert!(strict_first_playlist(&response, "PLsample").is_err());
        assert!(strict_playlist_continuation(&response, "PLsample").is_err());
    }
}

#[test]
fn malformed_or_duplicate_token_advertisements_are_not_terminal_pages() {
    for token in [json!(""), json!("has&query"), json!("%GG"), json!("dangling%"), json!(null), json!(12), json!("x".repeat(4097))] {
        assert!(strict_playlist_continuation(&json!({"continuationItems": [marker(token)]}), "PLsample").is_err());
    }
    for invalid in [
        json!({"contents": [], "continuations": null}),
        json!({"contents": [], "continuations": [{}]}),
        json!({"contents": [], "continuationCommand": {"token": "NEXT"}}),
        json!({"contents": [], "continuations": [{"nextContinuationData": {"continuation": "NEXT"}}, {"nextContinuationData": {"continuation": "NEXT"}}]}),
        json!({"contents": [marker(json!("NEXT"))], "continuations": [{"nextContinuationData": {"continuation": "NEXT"}}]}),
        json!({"contents": [marker(json!("NEXT")), track("after_marker")]}),
    ] {
        assert!(strict_first_playlist(&first(invalid.clone()), "PLsample").is_err(), "{invalid}");
    }
}

#[test]
fn continuation_shapes_require_exactly_one_well_typed_list() {
    for valid in [
        continuation(vec![track("one")], None),
        json!({"musicPlaylistShelfContinuation": {"contents": []}}),
        json!({"continuationContents": {"musicShelfContinuation": {"contents": []}}}),
        json!({"continuationItems": []}),
        json!({"onResponseReceivedActions": [{"appendContinuationItemsAction": {"continuationItems": [track("one")]}}]}),
        json!({"onResponseReceivedEndpoints": [{"appendContinuationItemsAction": {"continuationItems": []}}]}),
    ] {
        assert!(strict_playlist_continuation(&valid, "PLsample").is_ok(), "{valid}");
    }
    for invalid in [
        json!({}), json!({"continuationContents": {"unknownShelf": {"contents": []}}}),
        json!({"continuationContents": {"musicPlaylistShelfContinuation": {}}}),
        json!({"continuationItems": null}),
        json!({"onResponseReceivedActions": [{"appendContinuationItemsAction": {}}]}),
        json!({"onResponseReceivedActions": [{"openPopupAction": {}}, {"appendContinuationItemsAction": {"continuationItems": []}}]}),
        json!({"continuationItems": [], "musicPlaylistShelfContinuation": {"contents": []}}),
    ] {
        assert!(strict_playlist_continuation(&invalid, "PLsample").is_err(), "{invalid}");
    }
}

#[test]
fn unknown_and_unreadable_rows_cannot_disappear_from_membership() {
    for row in [json!({}), json!(null), json!({"unknownRenderer": {}}), json!({"musicResponsiveListItemRenderer": {}}),
        json!({"musicMultiRowListItemRenderer": {"title": {"simpleText": "Unavailable"}}})] {
        assert!(strict_playlist_continuation(&continuation(vec![row], None), "PLsample").is_err());
    }
    let unavailable = json!({"musicResponsiveListItemRenderer": {
        "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Unavailable"}]}}}],
        "playlistItemData": {"videoId": "unavailable_id"}, "isPlayable": false
    }});
    let batch = strict_playlist_continuation(&continuation(vec![unavailable], None), "PLsample").unwrap();
    assert_eq!(batch.tracks[0].id, "unavailable_id");
    let unrelated_menu_id = json!({"musicResponsiveListItemRenderer": {
        "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Unavailable"}]}}}],
        "menu": {"watchEndpoint": {"videoId": "unrelated_suggestion"}}
    }});
    assert!(strict_playlist_continuation(&continuation(vec![unrelated_menu_id], None), "PLsample").is_err());
    let mut conflicting = track("title_id");
    conflicting["musicResponsiveListItemRenderer"]["playlistItemData"] = json!({"videoId": "different_id"});
    assert!(strict_playlist_continuation(&continuation(vec![conflicting], None), "PLsample").is_err());
}

#[test]
fn tokens_cycles_and_unfinished_chains_never_produce_snapshots() {
    assert!(StrictPlaylistChain::default().finish(None).is_err());
    let mut unfinished = StrictPlaylistChain::default();
    unfinished.append(batch(1, Some("A"))).unwrap();
    assert!(unfinished.finish(None).is_err());
    let mut cycle = StrictPlaylistChain::default();
    cycle.append(batch(1, Some("A"))).unwrap();
    cycle.append(batch(1, Some("B"))).unwrap();
    assert!(cycle.append(batch(1, Some("A"))).is_err());
    let mut immediate = StrictPlaylistChain::default();
    immediate.append(batch(0, Some("A"))).unwrap();
    assert!(immediate.append(batch(0, Some("A"))).is_err());
    let mut invalid = StrictPlaylistChain::default();
    assert!(invalid.append(batch(0, Some("invalid&token"))).is_err());
}

#[test]
fn page_and_track_caps_accept_only_terminal_boundaries() {
    let mut exact = StrictPlaylistChain::default();
    exact.append(batch(PLAYLIST_MAX_TRACKS, None)).unwrap();
    assert_eq!(exact.finish(None).unwrap().len(), PLAYLIST_MAX_TRACKS);
    for (count, next) in [(PLAYLIST_MAX_TRACKS, Some("NEXT")), (PLAYLIST_MAX_TRACKS + 1, None)] {
        assert!(StrictPlaylistChain::default().append(batch(count, next)).is_err());
    }
    let mut exact_pages = StrictPlaylistChain::default();
    for index in 0..PLAYLIST_TRACKS_MAX_PAGES - 1 {
        exact_pages.append(batch(0, Some(&format!("TOKEN{index}")))).unwrap();
    }
    exact_pages.append(batch(0, None)).unwrap();
    assert!(exact_pages.finish(Some(0)).unwrap().is_empty());
    let mut limited = StrictPlaylistChain::default();
    for index in 0..PLAYLIST_TRACKS_MAX_PAGES - 1 {
        limited.append(batch(0, Some(&format!("TOKEN{index}")))).unwrap();
    }
    assert!(limited.append(batch(0, Some("STILL_MORE"))).is_err());
    let mut count_mismatch = StrictPlaylistChain::default();
    count_mismatch.append(batch(1, None)).unwrap();
    assert!(count_mismatch.finish(Some(2)).is_err());
}

#[test]
fn cancellation_account_changes_and_local_edits_invalidate_completion() {
    let account = [7; 32];
    assert!(strict_snapshot_context(&account, Some(account), 4, 4, false).is_ok());
    assert_eq!(strict_snapshot_context(&account, Some(account), 4, 4, true).unwrap_err(), "aborted");
    assert_eq!(strict_snapshot_context(&account, None, 4, 4, false).unwrap_err(), "auth_changed");
    assert_eq!(strict_snapshot_context(&account, Some([8; 32]), 4, 4, false).unwrap_err(), "auth_changed");
    assert_eq!(strict_snapshot_context(&account, Some(account), 4, 5, false).unwrap_err(), "playlist_snapshot_changed");
}
