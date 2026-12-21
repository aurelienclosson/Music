//! Four-tier production lyrics resolution cascade:
//! 1. Optional cached offline lyrics lookup.
//! 2. YouTube Music `next` + unauthenticated `IOS_MUSIC` `browse` (timed karaoke cues).
//! 3. LRCLIB (`https://lrclib.net/api/get`) with strict `[mm:ss.xx]` LRC parser (synced or plain).
//! 4. YouTube Music `WEB_REMIX` plain lyrics fallback.
//!
//! Invariants:
//! - Timed `IOS_MUSIC` requests are ALWAYS invoked unauthenticated (`authed = false`) so session
//!   cookies are never sent under a mobile User-Agent.
//! - LRCLIB requests NEVER carry YouTube Music cookies or authorization headers and use a bounded
//!   request timeout so lyrics resolution cannot stall playback.

use std::time::Duration;

use reqwest::{header, Url};
use serde::Deserialize;
use serde_json::json;

use crate::catalog::model::{LyricLine, Lyrics};
use crate::catalog::parse;

use super::client::{locale, valid_id, YtmClient};

const IOS_MUSIC_VERSION: &str = "7.01.05";
const IOS_MUSIC_AGENT: &str =
    "com.google.ios.youtubemusic/7.01.05 (iPhone16,2; U; CPU iOS 17_5 like Mac OS X;)";
const LRCLIB_USER_AGENT: &str = "SeaowMusic/1.0 (https://github.com/aurelienclosson/Music)";
const LRCLIB_TIMEOUT: Duration = Duration::from_secs(6);

/// Optional track metadata hint improving LRCLIB matching when YTM lacks timed lyrics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LyricsTrackMeta {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_secs: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibResponse {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    #[serde(default)]
    instrumental: bool,
}

/// Parses an LRC timestamp body (`mm:ss`, `mm:ss.x`, `mm:ss.xx`, `mm:ss.xxx`, or `mm:ss:xx`)
/// into milliseconds from track start.
fn parse_lrc_timestamp_ms(tag: &str) -> Option<u64> {
    let (mins_s, rest) = tag.split_once(':')?;
    if mins_s.is_empty() || !mins_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mins: u64 = mins_s.parse().ok()?;

    let (secs_s, frac_s) = match rest.split_once(['.', ':']) {
        Some((s, f)) => (s, Some(f)),
        None => (rest, None),
    };
    if secs_s.is_empty() || secs_s.len() > 2 || !secs_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let secs: u64 = secs_s.parse().ok()?;
    if secs >= 60 {
        return None;
    }

    let frac_ms: u64 = match frac_s {
        None => 0,
        Some(f) if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) => return None,
        Some(f) => match f.len() {
            1 => f.parse::<u64>().ok()? * 100,
            2 => f.parse::<u64>().ok()? * 10,
            _ => f[..3].parse::<u64>().ok()?,
        },
    };

    mins.checked_mul(60)?
        .checked_add(secs)?
        .checked_mul(1_000)?
        .checked_add(frac_ms)
}

/// Parses an LRC synced lyrics document into chronologically ordered [`LyricLine`] cues.
///
/// Supports multiple timestamps on a single line (`[00:10.00][01:20.50] Chorus`), `[mm:ss.xx]`,
/// `[mm:ss.xxx]`, `[mm:ss.x]`, `[mm:ss:xx]`, and `[mm:ss]` formats, applies optional `[offset:N]`
/// headers, and ignores non-timestamp metadata tags (`[ar:]`, `[ti:]`, `[al:]`, etc.).
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let sanitized = parse::sanitize_unicode_spaces(lrc);
    let mut offset_ms: i64 = 0;
    let mut parsed: Vec<(u64, usize, String)> = Vec::new();
    let mut order = 0usize;

    for raw_line in sanitized.replace("\r\n", "\n").lines() {
        let mut cursor = raw_line.trim();
        if cursor.is_empty() {
            continue;
        }
        let mut timestamps: Vec<u64> = Vec::new();
        while let Some(after_open) = cursor.strip_prefix('[') {
            let Some(close_idx) = after_open.find(']') else {
                break;
            };
            let tag = &after_open[..close_idx];
            let next_cursor = &after_open[close_idx + 1..];
            if let Some(ms) = parse_lrc_timestamp_ms(tag.trim()) {
                timestamps.push(ms);
                cursor = next_cursor;
            } else if timestamps.is_empty() {
                // Check for optional global `[offset:+/-ms]` LRC tag.
                if let Some(val) = tag
                    .trim()
                    .strip_prefix("offset:")
                    .or_else(|| tag.trim().strip_prefix("OFFSET:"))
                {
                    if let Ok(parsed_offset) = val.trim().parse::<i64>() {
                        offset_ms = parsed_offset;
                    }
                }
                cursor = next_cursor.trim_start();
            } else {
                break;
            }
        }

        if timestamps.is_empty() {
            continue;
        }
        let text = cursor.trim();
        if text.is_empty() {
            continue;
        }
        for ms in timestamps {
            parsed.push((ms, order, text.to_owned()));
            order += 1;
        }
    }

    let mut lines: Vec<(u64, usize, String)> = parsed
        .into_iter()
        .map(|(ms, idx, text)| {
            let adjusted = if offset_ms >= 0 {
                ms.saturating_sub(offset_ms as u64)
            } else {
                ms.saturating_add(offset_ms.unsigned_abs())
            };
            (adjusted, idx, text)
        })
        .collect();
    lines.sort_by_key(|(ms, idx, _)| (*ms, *idx));

    lines
        .into_iter()
        .map(|(ms, _, text)| LyricLine {
            text,
            start_ms: Some(ms),
        })
        .collect()
}

/// Converts a plain multi-line lyrics block into untimed [`LyricLine`] entries.
pub fn parse_plain_lyrics(plain: &str) -> Vec<LyricLine> {
    let sanitized = parse::sanitize_unicode_spaces(plain);
    let lines: Vec<LyricLine> = sanitized
        .replace("\r\n", "\n")
        .lines()
        .map(|l| LyricLine {
            text: l.trim_end().to_owned(),
            start_ms: None,
        })
        .collect();
    if lines.iter().all(|l| l.text.is_empty()) {
        Vec::new()
    } else {
        lines
    }
}

impl YtmClient {
    /// Queries LRCLIB (`/api/get`) for synced or plain lyrics using track metadata.
    pub async fn fetch_lrclib_lyrics(
        &self,
        track_name: &str,
        artist_name: &str,
        album_name: Option<&str>,
        duration_secs: Option<u32>,
    ) -> Option<Lyrics> {
        let track = track_name.trim();
        let artist = artist_name.trim();
        if track.is_empty() || artist.is_empty() {
            return None;
        }

        let mut params: Vec<(&str, String)> = vec![
            ("track_name", track.to_owned()),
            ("artist_name", artist.to_owned()),
        ];
        if let Some(album) = album_name.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("album_name", album.to_owned()));
        }
        if let Some(dur) = duration_secs.filter(|&d| d > 0) {
            params.push(("duration", dur.to_string()));
        }

        let base = format!("{}/api/get", self.lrclib_base);
        let url = Url::parse_with_params(&base, &params).ok()?;
        let resp = self
            .http
            .get(url)
            .header(header::USER_AGENT, LRCLIB_USER_AGENT)
            .timeout(LRCLIB_TIMEOUT)
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let payload: LrcLibResponse = resp.json().await.ok()?;
        if payload.instrumental {
            return None;
        }
        if let Some(raw_synced) = payload.synced_lyrics.as_deref() {
            let lines = parse_lrc(raw_synced);
            if !lines.is_empty() {
                return Some(Lyrics {
                    lines,
                    synced: true,
                    source: Some("LRCLIB".into()),
                });
            }
        }
        if let Some(raw_plain) = payload.plain_lyrics.as_deref() {
            let lines = parse_plain_lyrics(raw_plain);
            if !lines.is_empty() {
                return Some(Lyrics {
                    lines,
                    synced: false,
                    source: Some("LRCLIB".into()),
                });
            }
        }
        None
    }

    /// Resolves track lyrics through the full 4-tier cascade:
    /// 1. Cached offline lyrics (when provided and non-empty).
    /// 2. YTM `next` + unauthenticated `IOS_MUSIC` `browse` (timed karaoke).
    /// 3. LRCLIB (`syncedLyrics` -> `plainLyrics`).
    /// 4. YTM `WEB_REMIX` plain lyrics fallback.
    pub async fn fetch_lyrics(
        &self,
        id: &str,
        lang: &str,
        meta: Option<&LyricsTrackMeta>,
        cached_offline: Option<Lyrics>,
    ) -> Result<Lyrics, String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }

        // Tier 1: Cached offline lyrics.
        if let Some(cached) = cached_offline.filter(|l| !l.lines.is_empty()) {
            return Ok(cached);
        }

        // Tier 2: YTM `next` + unauthenticated `IOS_MUSIC` timed karaoke lyrics.
        let next_res = self
            .call("next", json!({"videoId": id, "isAudioOnly": true}), lang)
            .await;

        let (browse_id, played) = match &next_res {
            Ok(next) => (parse::lyrics_browse_id(next), parse::played(next)),
            Err(_) => (None, None),
        };

        if let Some(ref bid) = browse_id {
            let (hl, gl) = locale(lang);
            let ios = json!({
                "clientName": "IOS_MUSIC",
                "clientVersion": IOS_MUSIC_VERSION,
                "hl": hl,
                "gl": gl
            });
            let url = format!("{}/browse?prettyPrint=false", self.api_base);
            if let Ok(answer) = self
                .send(
                    url,
                    json!({"browseId": bid}),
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
        }

        // Tier 3: LRCLIB synced/plain fallback using caller metadata merged with YTM `played`.
        let eff_title = meta
            .and_then(|m| m.title.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                played
                    .as_ref()
                    .map(|p| p.title.trim())
                    .filter(|s| !s.is_empty())
            });
        let eff_artist = meta
            .and_then(|m| m.artist.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                played
                    .as_ref()
                    .map(|p| p.artist.trim())
                    .filter(|s| !s.is_empty())
            });
        let eff_album = meta
            .and_then(|m| m.album.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let eff_duration = meta
            .and_then(|m| m.duration_secs)
            .filter(|&d| d > 0)
            .or_else(|| played.as_ref().map(|p| p.seconds).filter(|&d| d > 0));

        if let (Some(title), Some(artist)) = (eff_title, eff_artist) {
            if let Some(lrclib) = self
                .fetch_lrclib_lyrics(title, artist, eff_album, eff_duration)
                .await
            {
                return Ok(lrclib);
            }
        }

        // Propagate the YTM `next` failure if LRCLIB could not rescue it.
        next_res?;

        // Tier 4: YTM `WEB_REMIX` plain lyrics fallback.
        let Some(bid) = browse_id else {
            return Ok(Lyrics::default());
        };
        let answer = self
            .call("browse", json!({"browseId": bid}), lang)
            .await?;
        Ok(parse::lyrics_plain(&answer).unwrap_or_default())
    }

    /// Convenience wrapper that checks [`crate::offline::manager::OfflineManager::read_cached_lyrics`]
    /// as Tier 1 before invoking [`YtmClient::fetch_lyrics`].
    pub async fn fetch_lyrics_with_offline(
        &self,
        id: &str,
        lang: &str,
        meta: Option<&LyricsTrackMeta>,
        offline: Option<&crate::offline::manager::OfflineManager>,
    ) -> Result<Lyrics, String> {
        let cached = offline.and_then(|mgr| mgr.read_cached_lyrics(id));
        self.fetch_lyrics(id, lang, meta, cached).await
    }
}
