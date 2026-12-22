//! Live YouTube Music Home Mood chip parameter capture and mood-tailored
//! feed resolution (`mood_chill`, `mood_focus`, `mood_night`) for [`YtmClient`].

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::catalog::model::{Entry, Kind, Page, Shelf};
use crate::catalog::parse;

use super::client::YtmClient;

const PLAYLISTS_FILTER_PARAMS: &str = "Eg-KAQwIABAAGAAgACgBMABqChAEEAMQCRAFEAo%3D";

fn canonical_mood_key(label: &str) -> Option<&'static str> {
    let lower = label.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower.contains("détente")
        || lower.contains("detente")
        || lower.contains("relax")
        || lower.contains("chill")
        || lower.contains("calme")
        || lower.contains("calm")
    {
        return Some("mood_chill");
    }
    if lower.contains("concentration")
        || lower.contains("focus")
        || lower.contains("travail")
        || lower.contains("study")
        || lower.contains("work")
    {
        return Some("mood_focus");
    }
    if lower.contains("sommeil")
        || lower.contains("sleep")
        || lower.contains("nuit")
        || lower.contains("night")
        || lower.contains("soir")
        || lower.contains("midnight")
    {
        return Some("mood_night");
    }
    None
}

fn chip_text(node: &Value) -> String {
    if let Some(s) = node.as_str() {
        return s.to_owned();
    }
    if let Some(s) = node.get("simpleText").and_then(Value::as_str) {
        return s.to_owned();
    }
    if let Some(runs) = node.get("runs").and_then(Value::as_array) {
        return runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .collect::<String>();
    }
    String::new()
}

/// Scans an InnerTube `FEmusic_home` payload for `chipCloudChipRenderer` mood
/// buttons and returns a map from Seaow mood section key (`mood_chill`,
/// `mood_focus`, `mood_night`) to YouTube Music's live `browseEndpoint.params`.
pub(super) fn extract_home_mood_params(raw: &Value) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut chips = Vec::new();
    parse::find_all(raw, "chipCloudChipRenderer", &mut chips);
    for chip in chips {
        let label = chip.get("text").map(chip_text).unwrap_or_default();
        let Some(mood_key) = canonical_mood_key(&label) else {
            continue;
        };
        let params = chip
            .pointer("/navigationEndpoint/browseEndpoint/params")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|p| !p.is_empty());
        if let Some(token) = params {
            out.entry(mood_key.to_owned())
                .or_insert_with(|| token.to_owned());
        }
    }
    out
}

fn mood_fallback_queries(section: &str, lang: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    let fr = lang.eq_ignore_ascii_case("fr");
    match section {
        "mood_chill" => {
            if fr {
                ("musique détente chill playlist", "détente acoustique chill", "Playlists Détente", "Titres Détente")
            } else {
                ("chill relax music playlist", "acoustic chill songs", "Chill Playlists", "Chill Tracks")
            }
        }
        "mood_focus" => {
            if fr {
                ("musique concentration focus travail playlist", "instrumental focus lo-fi", "Playlists Focus", "Titres pour se concentrer")
            } else {
                ("deep focus study instrumental playlist", "ambient focus music", "Focus Playlists", "Focus Tracks")
            }
        }
        _ => {
            if fr {
                ("musique nuit soirée chill playlist", "late night midnight lofi", "Ambiance Nuit", "Titres de Nuit")
            } else {
                ("late night chill midnight playlist", "midnight ambient night music", "Late Night Playlists", "Night Tracks")
            }
        }
    }
}

impl YtmClient {
    pub(super) fn store_home_mood_params(&self, raw: &Value) {
        let extracted = extract_home_mood_params(raw);
        if extracted.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.mood_chip_params.lock() {
            for (k, v) in extracted {
                guard.insert(k, v);
            }
        }
    }

    pub(super) async fn browse_home_mood(&self, section: &str, lang: &str) -> Result<Page, String> {
        let chip_param = self
            .mood_chip_params
            .lock()
            .ok()
            .and_then(|map| map.get(section).cloned());

        if let Some(param) = chip_param {
            if let Ok(data) = self
                .call(
                    "browse",
                    json!({
                        "browseId": "FEmusic_home",
                        "params": param
                    }),
                    lang,
                )
                .await
            {
                let page = parse::page(&data);
                if !page.shelves.is_empty() || !page.tracks.is_empty() {
                    return Ok(page);
                }
            }
        }

        // Guaranteed mood-specific curated fallback when YouTube Music omits a
        // chip (e.g. Night / Focus) or returns an empty feed.
        let (playlist_query, track_query, playlists_title, tracks_title) =
            mood_fallback_queries(section, lang);
        let pl_fut = self.call(
            "search",
            json!({
                "query": playlist_query,
                "params": PLAYLISTS_FILTER_PARAMS
            }),
            lang,
        );
        let tr_fut = self.call("search", json!({"query": track_query}), lang);
        let (pl_res, tr_res) = tokio::join!(pl_fut, tr_fut);

        let mut page = Page::default();
        let mut seen_collections: HashSet<String> = HashSet::new();
        let mut collections: Vec<Entry> = Vec::new();
        if let Ok(ref pl_data) = pl_res {
            let sr = parse::search(pl_data);
            for entry in sr.top.into_iter().chain(sr.entries) {
                if matches!(entry.kind, Kind::Playlist | Kind::Album)
                    && !entry.id.is_empty()
                    && seen_collections.insert(entry.id.clone())
                {
                    collections.push(entry);
                }
            }
        }

        let mut seen_tracks: HashSet<String> = HashSet::new();
        let mut tracks: Vec<Entry> = Vec::new();
        if let Ok(ref tr_data) = tr_res {
            let sr = parse::search(tr_data);
            for entry in sr.top.into_iter().chain(sr.entries) {
                if entry.kind == Kind::Track
                    && !entry.id.is_empty()
                    && seen_tracks.insert(entry.id.clone())
                {
                    tracks.push(entry);
                } else if matches!(entry.kind, Kind::Playlist | Kind::Album)
                    && !entry.id.is_empty()
                    && seen_collections.insert(entry.id.clone())
                {
                    collections.push(entry);
                }
            }
        }

        if !collections.is_empty() {
            page.shelves.push(Shelf {
                title: playlists_title.to_owned(),
                entries: collections.into_iter().take(16).collect(),
            });
        }
        if !tracks.is_empty() {
            let shelf_tracks: Vec<Entry> = tracks.iter().take(12).cloned().collect();
            page.tracks = tracks.into_iter().take(12).collect();
            page.shelves.push(Shelf {
                title: tracks_title.to_owned(),
                entries: shelf_tracks,
            });
        }

        if page.shelves.is_empty() && page.tracks.is_empty() {
            if let Err(err) = pl_res {
                return Err(err);
            }
            if let Err(err) = tr_res {
                return Err(err);
            }
        }
        Ok(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_live_mood_chip_params_from_home_payload() {
        let payload = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "header": {
                                        "chipCloudRenderer": {
                                            "chips": [
                                                {
                                                    "chipCloudChipRenderer": {
                                                        "text": { "runs": [{ "text": "Détente" }] },
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": {
                                                                "browseId": "FEmusic_home",
                                                                "params": "tok_chill"
                                                            }
                                                        }
                                                    }
                                                },
                                                {
                                                    "chipCloudChipRenderer": {
                                                        "text": { "runs": [{ "text": "Concentration" }] },
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": {
                                                                "browseId": "FEmusic_home",
                                                                "params": "tok_focus"
                                                            }
                                                        }
                                                    }
                                                },
                                                {
                                                    "chipCloudChipRenderer": {
                                                        "text": { "runs": [{ "text": "Sommeil" }] },
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": {
                                                                "browseId": "FEmusic_home",
                                                                "params": "tok_night"
                                                            }
                                                        }
                                                    }
                                                }
                                            ]
                                        }
                                    }
                                }
                            }
                        }
                    }]
                }
            }
        });
        let map = extract_home_mood_params(&payload);
        assert_eq!(map.get("mood_chill").map(String::as_str), Some("tok_chill"));
        assert_eq!(map.get("mood_focus").map(String::as_str), Some("tok_focus"));
        assert_eq!(map.get("mood_night").map(String::as_str), Some("tok_night"));
    }
}
