//! Real `SeaowRuntime` catalog mapper, local-clock `ListeningContext` helper, OS system browser
//! opener (zero WebView2), and pure-Rust stream solver diagnostics (`src/catalog/mod.rs`).

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use seaowcore::auth::is_trusted_auth_navigation;
use seaowcore::catalog::model::{Entry, Kind, Lyrics, Page, SearchResults, Shelf};
use seaowcore::offline::manager::OfflineSnapshot;
use seaowcore::resolver::{self, JsChallengeSolver};
use seaowcore::runtime::SeaowRuntime;
use seaowcore::taste::{ListeningContext, TasteTrackCandidate};
use seaowcore::ytm::LikeStatus;

use crate::state::library::{ArtistProfile, CatalogShelf, CatalogShelfEntry, CollectionCard, LibraryState};
use crate::state::player::TrackItem;
use crate::storage::StorageBanner;

/// Opens the unified pure-Rust [`SeaowRuntime`] anchored at `banner.local_dir` (automatically
/// migrating v1.0.x `Seaow/Music/{identity.json,master.key}` & `.seao` v2 offline vaults) and
/// `banner.config_dir`.
pub fn open_seaow_runtime(banner: &StorageBanner) -> Result<Arc<SeaowRuntime>, String> {
    SeaowRuntime::open(banner.local_dir.clone(), banner.config_dir.clone())
}

/// Human-readable in-process stream solver status displayed in `Settings -> Window & System`.
pub fn solver_status_label() -> String {
    let available = JsChallengeSolver::is_available();
    let order = resolver::choose_client_order(available, None);
    let engine = if available {
        "rquickjs + oxc (In-Process)"
    } else {
        "AndroidVr Direct"
    };
    format!(
        "{engine} \u{2022} {} -> {}",
        order[0].log_name(),
        order[1].log_name()
    )
}

/// Deterministically derives an atmospheric fallback hue `[0..360)` from a track/collection ID.
pub fn hue_from_id(seed: &str) -> u16 {
    let mut hash: u32 = 2166136261;
    for b in seed.bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(16777619);
    }
    (hash % 360) as u16
}

/// Converts a live YouTube Music [`Entry`] into a Desktop [`TrackItem`].
pub fn entry_to_track(entry: &Entry) -> TrackItem {
    let artist_id = entry
        .artist_id
        .clone()
        .or_else(|| entry.artists.first().map(|a| a.id.clone()))
        .unwrap_or_default();
    let artist_name = if !entry.artist.trim().is_empty() {
        entry.artist.clone()
    } else if !entry.artists.is_empty() {
        entry
            .artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        entry.subtitle.clone()
    };

    TrackItem {
        id: entry.id.clone(),
        title: entry.title.clone(),
        artist: artist_name,
        artist_id,
        artists: entry.artists.clone(),
        album: entry.album.clone(),
        album_id: entry.album_id.clone().unwrap_or_default(),
        duration_secs: entry.duration,
        hue: hue_from_id(&entry.id),
        cover_url: entry.cover.clone(),
        cover_override: None,
        explicit: entry.explicit,
        has_video_clip: entry.kind == Kind::Track,
        set_video_id: entry.set_video_id.clone(),
        like_status: LikeStatus::RemoveLike,
        stream_url: None,
        lyrics: Lyrics::default(),
        lyrics_loaded: false,
    }
}

/// Converts a local [`TasteTrackCandidate`] ("Pour toi maintenant") into a playable [`TrackItem`].
pub fn taste_candidate_to_track(cand: &TasteTrackCandidate) -> TrackItem {
    TrackItem {
        id: cand.id.clone(),
        title: cand.title.clone(),
        artist: cand.artist.clone(),
        artist_id: String::new(),
        artists: Vec::new(),
        album: cand.album.clone(),
        album_id: String::new(),
        duration_secs: cand.duration_secs,
        hue: hue_from_id(&cand.id),
        cover_url: cand.cover_url.clone(),
        cover_override: None,
        explicit: false,
        has_video_clip: true,
        set_video_id: None,
        like_status: LikeStatus::RemoveLike,
        stream_url: None,
        lyrics: Lyrics::default(),
        lyrics_loaded: false,
    }
}

/// Converts a catalog [`Entry`] representing an album, playlist, or podcast into [`CollectionCard`].
pub fn entry_to_collection(entry: &Entry) -> CollectionCard {
    let clean_id = entry.id.strip_prefix("VL").unwrap_or(&entry.id).to_owned();
    let author = if !entry.artist.trim().is_empty() {
        entry.artist.clone()
    } else {
        entry.subtitle.clone()
    };
    CollectionCard {
        id: clean_id.clone(),
        kind: entry.kind,
        title: entry.title.clone(),
        subtitle: entry.subtitle.clone(),
        author,
        artist_id: entry.artist_id.clone(),
        description: String::new(),
        hue: hue_from_id(&clean_id),
        cover_url: entry.cover.clone(),
        cover_override: None,
        tracks: Vec::new(),
        continuation: None,
        in_library: None,
        audio_playlist_id: None,
    }
}

/// Converts a catalog [`Entry`] representing an artist or profile into [`ArtistProfile`].
pub fn entry_to_artist(entry: &Entry) -> ArtistProfile {
    ArtistProfile {
        id: entry.id.clone(),
        name: entry.title.clone(),
        subscribers_label: entry.subtitle.clone(),
        bio: String::new(),
        hue: hue_from_id(&entry.id),
        cover_url: entry.cover.clone(),
        subscribed: None,
        top_tracks: Vec::new(),
        shelves: Vec::new(),
        songs_playlist_id: None,
    }
}

/// Maps any catalog [`Entry`] to its typed [`CatalogShelfEntry`] variant.
pub fn entry_to_shelf_entry(entry: &Entry) -> Option<CatalogShelfEntry> {
    if entry.id.trim().is_empty() || entry.title.trim().is_empty() {
        return None;
    }
    match entry.kind {
        Kind::Track | Kind::Episode => Some(CatalogShelfEntry::Track(entry_to_track(entry))),
        Kind::Album | Kind::Playlist | Kind::Podcast => {
            Some(CatalogShelfEntry::Collection(entry_to_collection(entry)))
        }
        Kind::Artist | Kind::Profile => Some(CatalogShelfEntry::Artist(entry_to_artist(entry))),
        Kind::Other => None,
    }
}

/// Converts a [`Shelf`] returned by InnerTube into a Desktop [`CatalogShelf`].
pub fn shelf_to_catalog_shelf(shelf: &Shelf) -> Option<CatalogShelf> {
    let entries: Vec<CatalogShelfEntry> = shelf
        .entries
        .iter()
        .filter_map(entry_to_shelf_entry)
        .collect();
    if entries.is_empty() {
        return None;
    }
    Some(CatalogShelf {
        title: shelf.title.clone(),
        entries,
    })
}

/// Converts a [`Page`] (`home`, `browse("explore"|"new"|"charts"|"podcasts")`) into [`CatalogShelf`]s.
pub fn page_to_shelves(page: &Page) -> Vec<CatalogShelf> {
    let mut out: Vec<CatalogShelf> = page
        .shelves
        .iter()
        .filter_map(shelf_to_catalog_shelf)
        .collect();
    if !page.tracks.is_empty() {
        let title = page
            .header
            .as_ref()
            .map(|h| h.title.clone())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| "Tracks".to_owned());
        out.insert(
            0,
            CatalogShelf {
                title,
                entries: page
                    .tracks
                    .iter()
                    .map(|e| CatalogShelfEntry::Track(entry_to_track(e)))
                    .collect(),
            },
        );
    }
    out
}

/// Converts a loaded collection [`Page`] (`album`, `playlist`, `podcast`) into [`CollectionCard`].
pub fn page_to_collection(kind: &str, id: &str, page: &Page) -> CollectionCard {
    let clean_id = id.strip_prefix("VL").unwrap_or(id).to_owned();
    let mapped_kind = match kind {
        "album" => Kind::Album,
        "podcast" => Kind::Podcast,
        _ => Kind::Playlist,
    };
    let header = page.header.as_ref();
    let tracks: Vec<TrackItem> = page.tracks.iter().map(entry_to_track).collect();
    let cover = header
        .and_then(|h| h.cover.clone())
        .or_else(|| tracks.first().and_then(|t| t.cover_url.clone()));
    let subtitle = header
        .map(|h| {
            if !h.stats.is_empty() {
                h.stats.clone()
            } else {
                h.subtitle.clone()
            }
        })
        .unwrap_or_default();
    CollectionCard {
        id: clean_id.clone(),
        kind: mapped_kind,
        title: header
            .map(|h| h.title.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| clean_id.clone()),
        subtitle,
        author: header.map(|h| h.artist.clone()).unwrap_or_default(),
        artist_id: header.and_then(|h| h.artist_id.clone()),
        description: header.map(|h| h.description.clone()).unwrap_or_default(),
        hue: hue_from_id(&clean_id),
        cover_url: cover,
        cover_override: None,
        tracks,
        continuation: page.continuation.clone(),
        in_library: header.and_then(|h| h.in_library),
        audio_playlist_id: header.and_then(|h| h.audio_playlist_id.clone()),
    }
}

/// Converts a loaded artist [`Page`] into [`ArtistProfile`].
pub fn page_to_artist(id: &str, page: &Page) -> ArtistProfile {
    let header = page.header.as_ref();
    ArtistProfile {
        id: id.to_owned(),
        name: header
            .map(|h| h.title.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| id.to_owned()),
        subscribers_label: header
            .map(|h| {
                if !h.stats.is_empty() {
                    h.stats.clone()
                } else {
                    h.subtitle.clone()
                }
            })
            .unwrap_or_default(),
        bio: header.map(|h| h.description.clone()).unwrap_or_default(),
        hue: hue_from_id(id),
        cover_url: header.and_then(|h| h.cover.clone()),
        subscribed: header.and_then(|h| h.subscribed),
        top_tracks: page.tracks.iter().map(entry_to_track).collect(),
        shelves: page.shelves.iter().filter_map(shelf_to_catalog_shelf).collect(),
        songs_playlist_id: page.songs_playlist_id.clone(),
    }
}

/// Converts live [`SearchResults`] (already re-ranked by `TasteEngine`) into typed UI entries.
pub fn map_search_results(
    results: &SearchResults,
) -> (Option<CatalogShelfEntry>, Vec<CatalogShelfEntry>) {
    let top = results.top.as_ref().and_then(entry_to_shelf_entry);
    let entries = results
        .entries
        .iter()
        .filter_map(entry_to_shelf_entry)
        .collect();
    (top, entries)
}

/// Synchronizes a real [`OfflineSnapshot`] from `SeaowRuntime::offline_snapshot()` into [`LibraryState`].
pub fn apply_offline_snapshot(library: &mut LibraryState, snap: &OfflineSnapshot) {
    library.downloaded_ids = snap.tracks.iter().map(|t| t.entry.id.clone()).collect();
    library.offline_tracks = snap.tracks.iter().map(|t| entry_to_track(&t.entry)).collect();
    for t in &library.offline_tracks.clone() {
        library.index_track(t.clone());
    }
    let track_map: std::collections::HashMap<String, TrackItem> = library
        .offline_tracks
        .iter()
        .map(|t| (t.id.clone(), t.clone()))
        .collect();
    library.offline_collections = snap
        .collections
        .iter()
        .map(|c| {
            let kind = match c.kind.as_str() {
                "album" => Kind::Album,
                "podcast" => Kind::Podcast,
                _ => Kind::Playlist,
            };
            let tracks = c
                .track_ids
                .iter()
                .filter_map(|id| track_map.get(id).cloned())
                .collect();
            CollectionCard {
                id: c.id.clone(),
                kind,
                title: c.title.clone(),
                subtitle: c.subtitle.clone(),
                author: c.artist.clone(),
                artist_id: c.artist_id.clone(),
                description: c.description.clone(),
                hue: hue_from_id(&c.id),
                cover_url: c.cover.clone(),
                cover_override: None,
                tracks,
                continuation: None,
                in_library: Some(true),
                audio_playlist_id: None,
            }
        })
        .collect();
    for col in &library.offline_collections.clone() {
        library.index_collection(col.clone());
    }
}

/// Returns the user's current local wall-clock hour (`0..=23`) for contextual `TasteEngine` scoring.
pub fn current_local_hour() -> u8 {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct SystemTimeWin {
            w_year: u16,
            w_month: u16,
            w_day_of_week: u16,
            w_day: u16,
            w_hour: u16,
            w_minute: u16,
            w_second: u16,
            w_milliseconds: u16,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            w_year: 0,
            w_month: 0,
            w_day_of_week: 0,
            w_day: 0,
            w_hour: 0,
            w_minute: 0,
            w_second: 0,
            w_milliseconds: 0,
        };
        // SAFETY: `GetLocalTime` populates the valid `SystemTimeWin` buffer.
        unsafe { GetLocalTime(&mut st) };
        (st.w_hour % 24) as u8
    }

    #[cfg(target_os = "linux")]
    {
        #[repr(C)]
        struct LibcTm {
            tm_sec: std::ffi::c_int,
            tm_min: std::ffi::c_int,
            tm_hour: std::ffi::c_int,
            tm_mday: std::ffi::c_int,
            tm_mon: std::ffi::c_int,
            tm_year: std::ffi::c_int,
            tm_wday: std::ffi::c_int,
            tm_yday: std::ffi::c_int,
            tm_isdst: std::ffi::c_int,
            tm_gmtoff: std::ffi::c_long,
            tm_zone: *const std::ffi::c_char,
        }
        extern "C" {
            fn localtime_r(timep: *const i64, result: *mut LibcTm) -> *mut LibcTm;
        }
        let secs = now_unix_secs() as i64;
        let mut tm = LibcTm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 0,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            tm_gmtoff: 0,
            tm_zone: std::ptr::null(),
        };
        // SAFETY: Both `secs` and `tm` are valid stack locals matching glibc `localtime_r` ABI.
        let ptr = unsafe { localtime_r(&secs, &mut tm) };
        if !ptr.is_null() && (0..=23).contains(&tm.tm_hour) {
            tm.tm_hour as u8
        } else {
            ((now_unix_secs() / 3600) % 24) as u8
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        ((now_unix_secs() / 3600) % 24) as u8
    }
}

/// Builds the active local [`ListeningContext`] for `TasteEngine` signals and queue ranking.
pub fn current_listening_context() -> ListeningContext {
    ListeningContext::new(current_local_hour(), false)
}

/// Current Unix epoch seconds.
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Opens a strictly allowlisted Google / YouTube Music sign-in URL in the OS default browser
/// (zero WebView2 process ever spawned).
pub fn open_trusted_auth_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| "invalid sign-in URL".to_owned())?;
    if !is_trusted_auth_navigation(&parsed) {
        return Err("refused untrusted sign-in URL".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        let op: Vec<u16> = std::ffi::OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let target: Vec<u16> = std::ffi::OsStr::new(trimmed)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: Both `op` and `target` are valid NUL-terminated UTF-16 buffers.
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if rc <= 32 {
            return Err(format!("ShellExecuteW failed ({rc})"));
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("failed to launch system browser: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err("unsupported OS browser launcher".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::ReleaseChannel;

    #[test]
    fn open_seaow_runtime_uses_local_dir_and_migrates_v1_identity() {
        let root = std::env::temp_dir().join(format!("seaow_cat_rt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        banner.ensure_directories().unwrap();

        let runtime = open_seaow_runtime(&banner).expect("SeaowRuntime::open should succeed");
        assert_eq!(runtime.local_dir(), banner.local_dir.as_path());
        assert_eq!(runtime.config_dir(), banner.config_dir.as_path());
        assert!(!runtime.auth_snapshot().signed_in);
        assert!(current_local_hour() < 24);
        assert!(solver_status_label().contains("WEB_REMIX"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn trusted_auth_url_guard_rejects_untrusted_origins() {
        assert!(open_trusted_auth_url("https://evil.example/login").is_err());
        assert!(open_trusted_auth_url("javascript:alert(1)").is_err());
    }
}
