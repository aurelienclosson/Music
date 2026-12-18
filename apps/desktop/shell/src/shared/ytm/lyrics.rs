//! Synchronized (Karaoke) and plain lyrics resolution with encrypted offline cache fallback.
//!
//! Invariants:
//! - Timed lyrics require the `IOS_MUSIC` InnerTube client, which is ALWAYS invoked unauthenticated
//!   (`authed = false`) so account cookies are never sent under a spoofed mobile User-Agent.

use std::sync::Arc;

use serde_json::json;
use tauri::{Manager, State};

use super::client::{locale, valid_id, Ytm, API};
use super::model::Lyrics;
use super::parse;

/// Timed lyrics are only given to the iOS music client, which gets no account cookies from us.
const IOS_MUSIC_VERSION: &str = "7.01.05";
const IOS_MUSIC_AGENT: &str =
    "com.google.ios.youtubemusic/7.01.05 (iPhone16,2; U; CPU iOS 17_5 like Mac OS X;)";

impl Ytm {
    /// Fetches synchronized (Karaoke) or plain lyrics for a track from YouTube Music.
    pub async fn fetch_lyrics(&self, id: &str, lang: &str) -> Result<Lyrics, String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }
        let next = self
            .call("next", json!({"videoId": id, "isAudioOnly": true}), lang)
            .await?;
        let Some(browse_id) = parse::lyrics_browse_id(&next) else {
            return Ok(Lyrics::default());
        };
        let (hl, gl) = locale(lang);
        let ios = json!({
            "clientName": "IOS_MUSIC",
            "clientVersion": IOS_MUSIC_VERSION,
            "hl": hl,
            "gl": gl
        });
        let url = format!("{API}/browse?prettyPrint=false");
        if let Ok(answer) = self
            .send(
                url,
                json!({"browseId": browse_id}),
                ios,
                Some(IOS_MUSIC_AGENT),
                false,
            )
            .await
        {
            if let Some(lyrics) = parse::lyrics_timed(&answer) {
                return Ok(lyrics);
            }
        }
        let answer = self
            .call("browse", json!({"browseId": browse_id}), lang)
            .await?;
        Ok(parse::lyrics_plain(&answer).unwrap_or_default())
    }
}

/// The lyrics of a song: timed lines when the service has them, else the plain text, else nothing.
#[tauri::command]
pub async fn ytm_lyrics(
    app: tauri::AppHandle,
    ytm: State<'_, Ytm>,
    id: String,
    lang: String,
) -> Result<Lyrics, String> {
    if !valid_id(&id) {
        return Err("invalid id".into());
    }
    if let Some(offline) = app.try_state::<Arc<crate::offline::OfflineStore>>() {
        if let Some(cached) = offline.get_lyrics(&id) {
            return Ok(cached);
        }
    }
    ytm.fetch_lyrics(&id, &lang).await
}
