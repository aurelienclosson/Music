//! Turns YouTube Music's InnerTube JSON payloads into the strongly-typed domain models in
//! `catalog::model`.
//!
//! InnerTube responses are deeply nested and their paths drift over time, so parsers locate items
//! by renderer name rather than fixed structural paths and classify every entry by its navigation
//! target (e.g., `watchEndpoint` -> track, `…_ALBUM` -> album) instead of translated UI labels.
//! Malformed or unrecognized renderers are skipped rather than failing an entire page.

mod browse;
mod header;
mod items;
mod lyrics;
mod navigation;
mod playlist;
mod search;

#[cfg(test)]
mod tests_items;
#[cfg(test)]
mod tests_pages;
#[cfg(test)]
mod tests_playlists;

pub(crate) use browse::is_suggestions_shelf;
pub use browse::{artist_songs_playlist, history, page, page_shape};
pub use items::{list_item, multi_row, two_row};
pub use lyrics::{lyrics_browse_id, lyrics_plain, lyrics_timed, pick_clip, played, Played};
#[cfg(test)]
pub use lyrics::video_counterpart;
pub use navigation::{find_all, fix_comma_spacing, is_stat, sanitize_unicode_spaces};
#[cfg(test)]
pub use playlist::extract_playlist_continuation_ids_into;
pub use playlist::{
    choices_shape, extract_playlist_continuation_into, parse_stats_track_count, playlist_choices,
    playlist_order, playlist_panel_page,
};
pub use search::{search, suggestions};
