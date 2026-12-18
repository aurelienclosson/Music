//! Paginated library playlist enumeration for the signed-in YouTube Music account.
//!
//! Walks `FEmusic_liked_playlists` grid continuations up to [`LIBRARY_MAX_PAGES`] while guarding
//! against repeated continuation tokens, normalizing away leading `"VL"` prefixes, and
//! deduplicating playlists by canonical ID.

use std::collections::HashSet;

use serde_json::json;
use tauri::State;

use super::client::{valid_token, Ytm, API};
use super::model::{Entry, Kind};
use super::parse;

/// Pages of the library read at most (a page holds a few dozen playlists).
const LIBRARY_MAX_PAGES: usize = 40;

/// Every playlist of the account's library, in the order the service gives them: the first page and
/// then each continuation of the grid (a long library does not fit in the first answer).
#[tauri::command]
pub async fn ytm_library(ytm: State<'_, Ytm>, lang: String) -> Result<Vec<Entry>, String> {
    let first = ytm
        .call("browse", json!({"browseId": "FEmusic_liked_playlists"}), &lang)
        .await?;
    log::info!("library page: {}", parse::page_shape(&first));
    let mut page = parse::page(&first);
    let mut found: Vec<Entry> = Vec::new();
    let mut seen_tokens: HashSet<String> = HashSet::new();
    for turn in 0..LIBRARY_MAX_PAGES {
        let all_entries = page
            .shelves
            .iter()
            .flat_map(|s| s.entries.iter())
            .chain(page.tracks.iter());
        for entry in all_entries {
            let is_pl = entry.kind == Kind::Playlist
                || entry.id.starts_with("PL")
                || entry.id.starts_with("RD")
                || entry.id.starts_with("VL")
                || entry.id == "LM";
            if is_pl {
                let mut pl = entry.clone();
                pl.kind = Kind::Playlist;
                if pl.id.starts_with("VL") {
                    pl.id = pl.id.strip_prefix("VL").unwrap_or(&pl.id).to_owned();
                }
                if !found.iter().any(|f| f.id == pl.id) {
                    found.push(pl);
                }
            }
        }
        let Some(token) = page.continuation.take().filter(|t| valid_token(t)) else {
            break;
        };
        if !seen_tokens.insert(token.clone()) {
            log::warn!("library continuation turn {turn} repeated token; stopping pagination");
            break;
        }
        let url =
            format!("{API}/browse?ctoken={token}&continuation={token}&type=next&prettyPrint=false");
        let answer = match ytm.post(url, json!({}), &lang).await {
            Ok(ans) => ans,
            Err(e) => {
                log::warn!(
                    "library continuation turn {turn} failed ({e}); returning {} playlists gathered so far",
                    found.len()
                );
                break;
            }
        };
        if turn == 0 {
            log::info!("library continuation: {}", parse::page_shape(&answer));
        }
        page = parse::page(&answer);
    }
    log::info!("library: {} playlists", found.len());
    Ok(found)
}
