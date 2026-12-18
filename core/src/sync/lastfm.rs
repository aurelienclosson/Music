//! Pure Rust Last.fm HTTPS API client pinned strictly to `ws.audioscrobbler.com`.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

const LASTFM_TIMEOUT: Duration = Duration::from_secs(15);
const LASTFM_URL: &str = "https://ws.audioscrobbler.com/2.0/";
const ALLOWED_METHODS: [&str; 3] = [
    "auth.getMobileSession",
    "track.updateNowPlaying",
    "track.scrobble",
];
const MAX_PARAMS: usize = 20;
const MAX_PARAM_VALUE_LEN: usize = 512;

static LASTFM_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn lastfm_client() -> &'static reqwest::Client {
    LASTFM_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("SeaowMusic/1.0.0 (https://music.seaow.com)")
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(LASTFM_TIMEOUT)
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(60))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(5)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

pub fn validate_params(params: &HashMap<String, String>) -> Result<(), String> {
    if params.is_empty() || params.len() > MAX_PARAMS {
        return Err("invalid_lastfm_params".into());
    }
    let method = params.get("method").map(String::as_str).unwrap_or("");
    if !ALLOWED_METHODS.contains(&method) {
        return Err("unsupported_lastfm_method".into());
    }
    for (k, v) in params {
        if k.is_empty()
            || k.len() > 64
            || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || v.len() > MAX_PARAM_VALUE_LEN
        {
            return Err("invalid_lastfm_params".into());
        }
    }
    Ok(())
}

/// Proxies Last.fm API calls over HTTPS pinned strictly to `ws.audioscrobbler.com`.
pub async fn post(params: HashMap<String, String>) -> Result<String, String> {
    validate_params(&params)?;
    let client = lastfm_client();

    let mut last_error = "network".to_owned();
    for attempt in 0..3 {
        let res = match client.post(LASTFM_URL).form(&params).send().await {
            Ok(resp) => resp,
            Err(e) => {
                let err_str = e.to_string().to_lowercase();
                let is_transient = e.is_timeout()
                    || e.is_connect()
                    || err_str.contains("connection reset")
                    || err_str.contains("connection closed")
                    || err_str.contains("broken pipe")
                    || err_str.contains("10054");

                if is_transient && attempt + 1 < 3 {
                    log::warn!(
                        "Last.fm transient network error (attempt {}): {}; retrying...",
                        attempt + 1,
                        e.without_url()
                    );
                    tokio::time::sleep(Duration::from_millis(300 * (1 << attempt))).await;
                    continue;
                }
                return Err(format!("Last.fm network error: {}", e.without_url()));
            }
        };

        let status = res.status();
        if (status == reqwest::StatusCode::SERVICE_UNAVAILABLE
            || status == reqwest::StatusCode::BAD_GATEWAY
            || status == reqwest::StatusCode::GATEWAY_TIMEOUT)
            && attempt + 1 < 3
        {
            log::warn!(
                "Last.fm answered {status} (attempt {}); retrying...",
                attempt + 1
            );
            tokio::time::sleep(Duration::from_millis(400 * (1 << attempt))).await;
            continue;
        }

        match res.text().await {
            Ok(text) => return Ok(text),
            Err(e) => {
                let err_str = e.to_string().to_lowercase();
                let is_transient =
                    e.is_timeout() || err_str.contains("reset") || err_str.contains("closed");
                if is_transient && attempt + 1 < 3 {
                    tokio::time::sleep(Duration::from_millis(300 * (1 << attempt))).await;
                    continue;
                }
                last_error = e.without_url().to_string();
                return Err(last_error);
            }
        }
    }

    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lastfm_param_validation_enforces_method_allowlist() {
        let mut ok = HashMap::new();
        ok.insert("method".into(), "track.scrobble".into());
        ok.insert("track".into(), "Song".into());
        assert!(validate_params(&ok).is_ok());

        let mut bad = HashMap::new();
        bad.insert("method".into(), "user.deleteAccount".into());
        assert!(validate_params(&bad).is_err());
    }
}
