//! Consumer-safe offline collection title sanitization preventing raw YouTube IDs
//! (`PL...`, `VL...`, `OLAK...`, `RD...`, `UU...`, `LL...`, `MPREb_...`, `MPSP...`) from being
//! persisted or surfaced in UI snapshots while preserving legitimate human titles.

use crate::ytm::{is_playlist_backed_id, strip_vl_prefix, valid_id};

fn looks_like_yt_collection_id(id: &str) -> bool {
    is_playlist_backed_id(id) || id.starts_with("MPREb_") || id.starts_with("MPSP")
}

fn strip_yt_collection_prefix(id: &str) -> Option<&str> {
    id.strip_prefix("MPREb_")
        .or_else(|| id.strip_prefix("OLAK"))
        .or_else(|| id.strip_prefix("MPSP"))
        .or_else(|| id.strip_prefix("PL"))
        .or_else(|| id.strip_prefix("RD"))
        .or_else(|| id.strip_prefix("UU"))
        .or_else(|| id.strip_prefix("LL"))
}

fn has_id_entropy(suffix: &str) -> bool {
    let mut has_upper = false;
    let mut has_lower = false;
    for b in suffix.bytes() {
        if b.is_ascii_digit() || b == b'_' || b == b'-' {
            return true;
        }
        if b.is_ascii_uppercase() {
            has_upper = true;
        } else if b.is_ascii_lowercase() {
            has_lower = true;
        }
        if has_upper && has_lower {
            return true;
        }
    }
    false
}

/// Returns `true` when `candidate` is empty or looks like a raw YouTube collection identifier
/// rather than a human-authored title.
pub(crate) fn is_raw_youtube_collection_id(candidate: &str, bare_id: &str) -> bool {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return true;
    }
    let candidate_bare = strip_vl_prefix(trimmed);
    let target_bare = strip_vl_prefix(bare_id.trim());
    if !valid_id(candidate_bare) {
        return false;
    }
    if candidate_bare == target_bare && looks_like_yt_collection_id(target_bare) {
        return true;
    }
    if looks_like_yt_collection_id(candidate_bare) && candidate_bare.len() >= 10 {
        if candidate_bare.starts_with("MPREb_") {
            return true;
        }
        if let Some(rest) = strip_yt_collection_prefix(candidate_bare) {
            return has_id_entropy(rest);
        }
    }
    false
}

/// Resolves a consumer-safe collection title that NEVER falls back to a raw YouTube ID
/// (`PL...`, `VL...`, `OLAK...`, `RD...`, `MPREb_...`, `MPSP...`) while keeping legitimate human
/// titles intact.
pub(crate) fn resolve_safe_collection_title(
    header_title: Option<&str>,
    existing_title: Option<&str>,
    first_track_album: Option<&str>,
    kind: &str,
    bare_id: &str,
) -> String {
    if let Some(t) = header_title.filter(|t| !is_raw_youtube_collection_id(t, bare_id)) {
        return t.trim().to_owned();
    }
    if let Some(t) = existing_title.filter(|t| !is_raw_youtube_collection_id(t, bare_id)) {
        return t.trim().to_owned();
    }
    if kind.eq_ignore_ascii_case("album") {
        if let Some(t) = first_track_album.filter(|t| !is_raw_youtube_collection_id(t, bare_id)) {
            return t.trim().to_owned();
        }
    }
    match kind.trim().to_ascii_lowercase().as_str() {
        "album" => "Album".into(),
        "podcast" => "Podcast".into(),
        _ => "Playlist".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_legitimate_human_titles_starting_with_youtube_prefixes() {
        let preserved = [
            ("PLANET HER", "album", "MPREb_doja"),
            ("PLASTIC BEACH", "album", "MPREb_gorillaz"),
            ("PLayer One", "playlist", "PLabc1234567"),
            ("PLanet Earth", "playlist", "PLabc1234567"),
            ("PLAYLIST 2026", "playlist", "PLabc1234567"),
            ("PLUIE D'AUTOMNE", "playlist", "PLabc1234567"),
            ("PLAYGROUND", "album", "MPREb_12345"),
            ("PLAYSTATION", "playlist", "PLabc1234567"),
            ("RDV au soleil", "playlist", "PLabc1234567"),
            ("LL Cool J Hits", "playlist", "PLabc1234567"),
            ("OLAK Summer Vibes", "playlist", "PLabc1234567"),
            ("MPSP Fan Show", "podcast", "MPSP1234567"),
            ("UUU Symphony", "playlist", "PLabc1234567"),
        ];
        for (title, kind, id) in preserved {
            assert!(
                !is_raw_youtube_collection_id(title, id),
                "must NOT misclassify human title {title:?} as raw ID"
            );
            assert_eq!(
                resolve_safe_collection_title(Some(title), None, None, kind, id),
                title
            );
        }
    }

    #[test]
    fn rejects_raw_youtube_collection_ids_and_falls_back_cleanly() {
        let raw_cases = [
            ("PLCsHQTaZQCjA", "playlist", "PLCsHQTaZQCjA", "Playlist"),
            ("VLPLCsHQTaZQCjA", "playlist", "PLCsHQTaZQCjA", "Playlist"),
            ("OLAK5uy_1234567890", "album", "OLAK5uy_1234567890", "Album"),
            ("RDAMVMdQw4w9WgXcQ", "playlist", "RDAMVMdQw4w9WgXcQ", "Playlist"),
            ("MPREb_1234567890", "album", "MPREb_1234567890", "Album"),
            ("MPSP1234567890", "podcast", "MPSP1234567890", "Podcast"),
            ("MPSPtest", "podcast", "MPSPtest", "Podcast"),
            ("OLAK5uy_other1234", "album", "MPREb_different", "Album"),
            ("PLCsHQTaZQCjA", "playlist", "PLDifferent999", "Playlist"),
            ("   ", "playlist", "PLCsHQTaZQCjA", "Playlist"),
        ];
        for (raw, kind, id, expected) in raw_cases {
            assert!(
                is_raw_youtube_collection_id(raw, id),
                "must reject raw ID {raw:?} (target {id:?})"
            );
            assert_eq!(
                resolve_safe_collection_title(Some(raw), None, None, kind, id),
                expected
            );
        }
    }
}
