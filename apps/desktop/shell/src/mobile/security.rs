//! Keep the Android WebView with native bridges on application-owned pages.
//! Google sign-in uses its separate native WebView, without the application bridge.

use tauri::{plugin::TauriPlugin, Runtime, Url};

fn is_app_navigation(url: &Url, debug: bool) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else { return false };
    let scheme = url.scheme();
    if host == "tauri.localhost" && matches!(scheme, "http" | "https") {
        return url.port().is_none();
    }
    debug && scheme == "http" && matches!(host, "localhost" | "127.0.0.1")
        && url.port() == Some(5183)
}

pub fn navigation_guard<R: Runtime>() -> TauriPlugin<R> {
    tauri::plugin::Builder::new("mobile-navigation-guard")
        .on_navigation(|_, url| is_app_navigation(url, cfg!(debug_assertions)))
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packaged_pages_allow_routes_queries_hashes_and_standard_ports() {
        for raw in ["http://tauri.localhost/", "https://tauri.localhost/",
            "http://tauri.localhost:80/library?tab=downloaded#top",
            "https://tauri.localhost:443/playlist/test"] {
            assert!(is_app_navigation(&Url::parse(raw).unwrap(), false), "{raw}");
        }
    }

    #[test]
    fn bridge_pages_reject_remote_urls_lookalikes_userinfo_and_custom_schemes() {
        for raw in ["https://accounts.google.com/", "https://evil.test/",
            "https://tauri.localhost.evil.test/", "https://eviltauri.localhost/",
            "http://tauri.localhost:5183/", "https://tauri.localhost:444/",
            "http://user@tauri.localhost/", "http://user:secret@tauri.localhost/",
            "file:///data/user/0/com.seaow.music/files/identity.json",
            "javascript:alert(1)", "data:text/html,hello", "about:blank",
            "https://tauri.localhost./"] {
            assert!(!is_app_navigation(&Url::parse(raw).unwrap(), false), "{raw}");
        }
    }

    #[test]
    fn development_exception_is_explicit_and_disabled_in_release() {
        for raw in ["http://localhost:5183/", "http://127.0.0.1:5183/library"] {
            let url = Url::parse(raw).unwrap();
            assert!(is_app_navigation(&url, true));
            assert!(!is_app_navigation(&url, false));
        }
        for raw in ["http://localhost:5184/", "https://localhost:5183/",
            "http://127.0.0.2:5183/", "http://localhost.evil.test:5183/"] {
            assert!(!is_app_navigation(&Url::parse(raw).unwrap(), true), "{raw}");
        }
    }
}
