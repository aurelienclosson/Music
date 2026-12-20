//! Unit tests for [`super::InnerTubeStreamResolver`] URL expiry, client failover, and SSRF guards.

use std::sync::{atomic::Ordering, Arc};

use crate::audio::Quality;
use crate::auth::{SignedAuthHeaders, YTM_WEB_USER_AGENT};
use crate::resolver::formats::{choose_client_order, StreamClient};

use super::*;

struct MockAuth(Option<SignedAuthHeaders>);

impl StreamAuthProvider for MockAuth {
    fn signed_auth_headers(&self) -> Option<SignedAuthHeaders> {
        self.0.clone()
    }
}

fn signed_in_mock() -> Arc<dyn StreamAuthProvider> {
    Arc::new(MockAuth(Some(SignedAuthHeaders {
        cookie: "SAPISID=test; SID=ok".into(),
        authorization: "SAPISIDHASH 1_0000".into(),
        authuser: "0".into(),
        page_id: None,
    })))
}

#[test]
fn stream_expiry_and_freshness_parse_url_expire_param() {
    assert_eq!(
        stream_expiry_unix("https://rr1.googlevideo.com/videoplayback?id=1&expire=1900000000&n=abc"),
        Some(1_900_000_000)
    );
    assert_eq!(
        stream_expiry_unix("https://rr1.googlevideo.com/videoplayback?id=1"),
        None
    );
    let fresh = ResolvedAudioStream {
        url: "https://rr1.googlevideo.com/videoplayback".into(),
        user_agent: YTM_WEB_USER_AGENT.into(),
        expires_at: now_unix_secs() + 3600,
        ping_url: None,
    };
    assert!(fresh.is_fresh());
    assert!(!(ResolvedAudioStream {
        expires_at: now_unix_secs() + 60,
        ..fresh
    })
    .is_fresh());
}

#[test]
fn playback_failure_flips_client_order_and_reset_clears_state() {
    let resolver = InnerTubeStreamResolver::with_auth_provider(signed_in_mock());
    resolver.record_client_used("dQw4w9WgXcQ", StreamClient::WebRemix);
    resolver.note_playback_failure("dQw4w9WgXcQ");
    let state = resolver
        .client_prefs
        .lock()
        .unwrap()
        .get("dQw4w9WgXcQ")
        .copied();
    assert_eq!(
        choose_client_order(true, state),
        [StreamClient::AndroidVr, StreamClient::WebRemix]
    );
    let before = resolver.epoch.load(Ordering::SeqCst);
    resolver.reset();
    assert!(resolver.epoch.load(Ordering::SeqCst) > before);
    assert!(resolver.client_prefs.lock().unwrap().is_empty());
}

#[tokio::test]
async fn register_playback_rejects_ssrf_and_non_youtube_ping_urls_before_network() {
    let resolver = InnerTubeStreamResolver::with_auth_provider(signed_in_mock());
    for bad in [
        "http://s.youtube.com/api/stats/playback",
        "https://127.0.0.1/api/stats/playback",
        "https://169.254.169.254/latest/meta-data/",
        "https://evil-youtube.com/api/stats/playback",
        "https://s.youtube.com:8443/api/stats/playback",
        "https://user:pass@s.youtube.com/api/stats/playback",
        "https://s.youtube.com/api\r\nX-Inject: 1",
    ] {
        assert_eq!(
            resolver.register_playback(bad).await.unwrap_err(),
            "history tracking destination rejected",
            "{bad}"
        );
    }
}

#[tokio::test]
async fn resolve_rejects_invalid_ids_and_signed_out_state() {
    let signed_out = InnerTubeStreamResolver::with_auth_provider(Arc::new(MockAuth(None)));
    assert_eq!(
        signed_out
            .resolve_audio("../etc/passwd", Quality::High)
            .await
            .unwrap_err(),
        "invalid track id"
    );
    assert_eq!(
        signed_out
            .resolve_video("bad id!", Some(720))
            .await
            .unwrap_err(),
        "invalid track id"
    );
    let signed_out_err = signed_out
        .resolve_audio("dQw4w9WgXcQ", Quality::High)
        .await
        .unwrap_err();
    assert!(
        signed_out_err.contains("signed out"),
        "expected signed out error without internal client tags, got: {signed_out_err}"
    );
    assert!(!signed_out_err.contains("WEB_REMIX"));
    assert!(!signed_out_err.contains("ANDROID_VR"));
}
