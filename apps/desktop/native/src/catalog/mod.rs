//! In-process native catalog, YouTube/InnerTube `boa_engine` JS challenge solver, stream format
//! selector, and `.seao` v2 encrypted byte-range offline vault runtime (`src/catalog/mod.rs`).
//!
//! Bridges `seaowcore::resolver`, `seaowcore::catalog::parse`, and `seaowcore::offline::seao`
//! directly into the single-process `seaowdesktop` binary with zero external processes (`deno`,
//! `yt-dlp`) and zero external filesystem caches.

use std::fs;
use std::path::{Path, PathBuf};

use seaowcore::audio::Quality;
use seaowcore::catalog::model::{Lyrics, Page, SearchResults};
use seaowcore::catalog::parse as catalog_parse;
use seaowcore::offline::seao::{self, SeaoHeader};
use seaowcore::resolver::{
    self, ClientTrackState, JsChallengeSolver, PageConfig, StreamClient,
};
use serde_json::Value;

/// Parsed catalog bundle combining InnerTube browse pages, search results, and timed lyrics.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatalogFeedBundle {
    pub page: Page,
    pub search: SearchResults,
    pub lyrics: Lyrics,
}

/// Pure-Rust in-process catalog, stream challenge solver, and `.seao` v2 offline container manager.
pub struct NativeCatalogRuntime {
    solver: JsChallengeSolver,
    active_player_id: Option<String>,
    offline_dir: PathBuf,
    /// Ephemeral 32-byte `.seao` v2 account master key held strictly in RAM and rotated on purge.
    account_key: [u8; 32],
}

impl NativeCatalogRuntime {
    /// Creates a new in-process catalog runtime confined to `offline_dir` (`Seaow/<channel>/offline`).
    pub fn new(offline_dir: PathBuf) -> Self {
        let account_key = seao::random_salt().unwrap_or([0x5a; 32]);
        Self {
            solver: JsChallengeSolver::new(),
            active_player_id: None,
            offline_dir,
            account_key,
        }
    }

    /// Returns the ordered InnerTube failover pair (`WEB_REMIX` <-> `ANDROID_VR`) for stream lookup.
    pub fn client_order(&self, track_state: Option<ClientTrackState>) -> [StreamClient; 2] {
        resolver::choose_client_order(JsChallengeSolver::is_available(), track_state)
    }

    /// Human-readable diagnostic summary displayed in `Settings -> Window & System`.
    pub fn solver_status_label(&self) -> String {
        let order = self.client_order(None);
        let engine = if JsChallengeSolver::is_available() {
            "boa_engine (In-Process)"
        } else {
            "AndroidVr Direct"
        };
        format!(
            "{engine} \u{2022} {} -> {} ({} cached players)",
            order[0].log_name(),
            order[1].log_name(),
            self.solver.cached_player_count()
        )
    }

    /// Extracts `PageConfig` from `music.youtube.com` bootstrap HTML and precompiles `player_js`
    /// inside `seaowcore::resolver::JsChallengeSolver` (`boa_engine` sandbox).
    pub fn ingest_bootstrap_player(
        &mut self,
        bootstrap_html: &str,
        player_js: &str,
    ) -> Result<PageConfig, String> {
        let config = resolver::parse_config(bootstrap_html)
            .ok_or_else(|| "missing InnerTube bootstrap PageConfig".to_owned())?;
        let pid = resolver::player_id(&config.player_path)
            .ok_or_else(|| "missing player_id in player_path".to_owned())?;
        self.solver
            .load_player(pid, player_js)
            .map_err(|err| err.to_string())?;
        self.active_player_id = Some(pid.to_owned());
        Ok(config)
    }

    /// Selects the best non-DRM stereo audio stream for `quality`, solves `sig` and `n` challenges
    /// in memory via `JsChallengeSolver`, and validates the resulting HTTPS media URL.
    pub fn resolve_audio_stream(
        &self,
        player_response: &Value,
        quality: Quality,
    ) -> Result<String, String> {
        if let Some((status, reason)) = resolver::playability_issue(player_response) {
            return Err(resolver::format_playability_error(
                "Track",
                status,
                reason.as_deref(),
            ));
        }

        let chosen = resolver::best_audio(player_response, quality)
            .ok_or_else(|| "no compatible stereo audio format in player response".to_owned())?;
        let format = resolver::read_format(chosen)
            .ok_or_else(|| "audio format rejected (missing or non-HTTPS URL)".to_owned())?;

        let raw_n = resolver::query_value(&format.url, "n");
        let mut solved_url = format.url.clone();

        if format.signature.is_some() || raw_n.is_some() {
            let pid = self
                .active_player_id
                .as_deref()
                .ok_or_else(|| "no YouTube player script loaded in JsChallengeSolver".to_owned())?;
            let (solved_sig, solved_n) = self
                .solver
                .solve_pair(pid, format.signature.as_deref(), raw_n.as_deref())
                .map_err(|err| err.to_string())?;

            let mut replacements: Vec<(&str, &str)> = Vec::new();
            if let Some(sig_val) = solved_sig.as_deref() {
                replacements.push((format.parameter.as_str(), sig_val));
            }
            if let Some(n_val) = solved_n.as_deref() {
                replacements.push(("n", n_val));
            }
            if !replacements.is_empty() {
                solved_url = resolver::with_params(&solved_url, &replacements);
            }
        }

        if !seao::is_allowed_stream_url(&solved_url) {
            return Err("resolved stream URL failed googlevideo/youtube HTTPS allowlist".into());
        }
        Ok(solved_url)
    }

    /// Parses InnerTube browse, search, and timed/plain lyrics JSON payloads via `seaowcore::catalog::parse`.
    pub fn parse_catalog_feed(
        &self,
        browse_payload: &Value,
        search_payload: &Value,
        lyrics_payload: &Value,
    ) -> CatalogFeedBundle {
        let page = catalog_parse::page(browse_payload);
        let search = catalog_parse::search(search_payload);
        let lyrics = catalog_parse::lyrics_timed(lyrics_payload)
            .or_else(|| catalog_parse::lyrics_plain(lyrics_payload))
            .unwrap_or_default();
        CatalogFeedBundle {
            page,
            search,
            lyrics,
        }
    }

    /// Validates a track identifier so `.seao` filenames never escape `Seaow/<channel>/offline`.
    pub fn offline_container_path(&self, track_id: &str) -> Result<PathBuf, String> {
        let clean = track_id.trim();
        if clean.is_empty()
            || clean.len() > 96
            || !clean
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("invalid offline track identifier".into());
        }
        Ok(self.offline_dir.join(format!("{clean}.seao")))
    }

    /// Atomically encrypts `plain` into an authenticated `.seao` v2 container (`ChaCha20-Poly1305`
    /// 64 KiB chunks + `HKDF-SHA256`) inside `Seaow/<channel>/offline`.
    pub fn seal_offline_track(
        &self,
        track_id: &str,
        plain: &[u8],
        mime_type: &str,
    ) -> Result<u64, String> {
        let path = self.offline_container_path(track_id)?;
        seao::write_encrypted_blob(&path, &self.account_key, plain, mime_type)
    }

    /// Reads and AEAD-decrypts an arbitrary byte slice `[start..=end]` from a `.seao` v2 container
    /// strictly in memory without writing plaintext to disk.
    pub fn read_offline_range(
        &self,
        track_id: &str,
        start: u64,
        end: u64,
    ) -> Result<(Vec<u8>, SeaoHeader), String> {
        let path = self.offline_container_path(track_id)?;
        seao::read_encrypted_range(&path, &self.account_key, start, end)
    }

    /// Deletes a single `.seao` container from `Seaow/<channel>/offline`.
    pub fn remove_offline_track(&self, track_id: &str) {
        if let Ok(path) = self.offline_container_path(track_id) {
            let _ = fs::remove_file(path);
        }
    }

    /// Atomically purges all `.seao` offline files in `offline_dir` and rotates the RAM master key.
    pub fn purge_offline_vault(&mut self) {
        purge_seao_files_in_dir(&self.offline_dir);
        self.account_key.fill(0);
        self.account_key = seao::random_salt().unwrap_or([0x9c; 32]);
    }

    /// Hydrates cached InnerTube bootstrap player JS, stream URLs, and lyrics from
    /// `Seaow/<channel>/cache/innertube_session.json` when present on disk.
    pub fn hydrate_cached_session(
        &mut self,
        cache_dir: &Path,
        quality: Quality,
        library: &mut crate::state::library::LibraryState,
    ) {
        let Ok(raw) = fs::read(cache_dir.join("innertube_session.json")) else {
            return;
        };
        let Ok(doc) = serde_json::from_slice::<Value>(&raw) else {
            return;
        };
        if let (Some(html), Some(js)) = (
            doc.get("bootstrapHtml").and_then(Value::as_str),
            doc.get("playerJs").and_then(Value::as_str),
        ) {
            let _ = self.ingest_bootstrap_player(html, js);
        }
        let bundle = self.parse_catalog_feed(
            doc.get("browse").unwrap_or(&Value::Null),
            doc.get("search").unwrap_or(&Value::Null),
            doc.get("lyrics").unwrap_or(&Value::Null),
        );
        if !bundle.lyrics.lines.is_empty() {
            if let Some(first) = library.on_rotation.first_mut() {
                first.lyrics = bundle.lyrics;
            }
        }
        if let Some(player_resp) = doc.get("playerResponse") {
            if let Ok(url) = self.resolve_audio_stream(player_resp, quality) {
                if let Some(first) = library.on_rotation.first_mut() {
                    first.stream_url = Some(url);
                }
            }
        }
    }
}

fn purge_seao_files_in_dir(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("seao"))
        {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SYNTHETIC_YT_PLAYER: &str = r#"var _yt_player={};(function(g){"use strict";var U=function(b,c){this.m={};if(b)this.set(b,c)};U.prototype.set=function(k,v){this.m[k]=v};U.prototype.get=function(k){return this.m[k]};U.prototype.go=function(){if(window.location.hostname==="www.youtube.com"){this.m.s=this.m.s?this.m.s.split("").reverse().join(""):null;this.m.n=this.m.n?"ok_"+this.m.n:null}};var f=function(a,b,c){var u=new U(b,c);u.set("alr","yes");return u};})(_yt_player);"#;

    #[test]
    fn native_catalog_solves_player_challenge_and_selects_best_audio_end_to_end() {
        let dir =
            std::env::temp_dir().join(format!("seaow_native_resolver_{}", std::process::id()));
        let mut runtime = NativeCatalogRuntime::new(dir.clone());

        assert_eq!(
            runtime.client_order(None),
            [StreamClient::WebRemix, StreamClient::AndroidVr]
        );
        assert!(runtime.solver_status_label().contains("boa_engine"));

        let bootstrap_html = r#"
            <html><head>
            <script>ytcfg.set({"INNERTUBE_CONTEXT_CLIENT_VERSION":"1.20261219.01.00","VISITOR_DATA":"CgtNativeVisitor\u003d"});</script>
            <script src="/s/player/8f4a21c9/player_ias.vflset/en_US/base.js"></script>
            </head></html>
        "#;
        let cfg = runtime
            .ingest_bootstrap_player(bootstrap_html, SYNTHETIC_YT_PLAYER)
            .expect("bootstrap HTML and synthetic player script should load");
        assert_eq!(cfg.client_version, "1.20261219.01.00");
        assert_eq!(cfg.visitor_data, "CgtNativeVisitor=");

        let player_response = json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 249,
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 64000,
                        "audioChannels": 2,
                        "signatureCipher": "s=wol&sp=sig&url=https%3A%2F%2Frr1---sn-test.googlevideo.com%2Fvideoplayback%3Fn%3Dlow77%26itag%3D249"
                    },
                    {
                        "itag": 251,
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 164000,
                        "audioChannels": 2,
                        "signatureCipher": "s=dcba9876&sp=sig&url=https%3A%2F%2Frr2---sn-test.googlevideo.com%2Fvideoplayback%3Fn%3Drace42%26itag%3D251"
                    }
                ]
            }
        });

        let resolved_high = runtime
            .resolve_audio_stream(&player_response, Quality::High)
            .expect("ciphered 164 kbps stream should resolve in-process");
        assert!(resolved_high.starts_with("https://rr2---sn-test.googlevideo.com/videoplayback?"));
        assert!(resolved_high.contains("n=ok_race42"));
        assert!(resolved_high.contains("sig=6789abcd"));

        let resolved_low = runtime
            .resolve_audio_stream(&player_response, Quality::Low)
            .expect("Low ceiling should select 64 kbps stream");
        assert!(resolved_low.contains("itag=249"));
        assert!(resolved_low.contains("sig=low"));
        assert!(resolved_low.contains("n=ok_low77"));
    }

    #[test]
    fn native_catalog_encrypts_and_decrypts_cross_chunk_seao_v2_ranges_in_ram() {
        let dir = std::env::temp_dir().join(format!("seaow_native_seao_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut runtime = NativeCatalogRuntime::new(dir.clone());

        // Reject path traversal identifiers.
        assert!(runtime.offline_container_path("../escape").is_err());

        // Build a 96 KiB deterministic audio payload spanning two 64 KiB `.seao` v2 AEAD chunks.
        let payload: Vec<u8> = (0..(96 * 1024))
            .map(|i| ((i * 31 + 17) & 0xff) as u8)
            .collect();

        let disk_bytes = runtime
            .seal_offline_track("trk_horizon_01", &payload, "audio/webm")
            .expect("sealing .seao v2 container should succeed");
        assert!(disk_bytes > payload.len() as u64);

        // Read across the 64 KiB chunk boundary (`65500..=65620`).
        let (slice, header) = runtime
            .read_offline_range("trk_horizon_01", 65_500, 65_620)
            .expect("cross-chunk AEAD range decryption should succeed");
        assert_eq!(header.mime_type, "audio/webm");
        assert_eq!(header.payload_len, payload.len() as u64);
        assert_eq!(slice.as_slice(), &payload[65_500..=65_620]);

        // Purging wipes `.seao` containers and rotates the in-memory key.
        runtime.purge_offline_vault();
        assert!(runtime
            .read_offline_range("trk_horizon_01", 0, 31)
            .is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn native_catalog_parses_innertube_feeds_via_seaowcore_catalog_parse() {
        let dir = std::env::temp_dir().join(format!("seaow_native_parse_{}", std::process::id()));
        let runtime = NativeCatalogRuntime::new(dir);
        let bundle = runtime.parse_catalog_feed(&json!({}), &json!({}), &json!({}));
        assert!(bundle.page.tracks.is_empty());
        assert!(bundle.search.entries.is_empty());
        assert!(bundle.lyrics.lines.is_empty());
    }
}
