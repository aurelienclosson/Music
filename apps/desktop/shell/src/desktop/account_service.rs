//! Official YouTube Music profile, kept outside the application's privileged windows.

use std::sync::Arc;

use serde::Deserialize;
use tauri::{AppHandle, State, Url, WebviewWindow};
#[cfg(not(target_os = "android"))]
use tauri::{webview::NewWindowResponse, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::auth::Auth;

const BOOTSTRAP: &str = include_str!("account_service.js");

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Profile,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Profile => "account-service-profile",
        }
    }

    fn title(self, lang: &str) -> &'static str {
        match (self, language(lang)) {
            (Self::Profile, "fr") => "YouTube Music · Mon profil",
            (Self::Profile, _) => "YouTube Music · My profile",
        }
    }
}

fn language(lang: &str) -> &'static str {
    if lang == "fr" { "fr" } else { "en" }
}

fn initial_url(authuser: &str, page_id: Option<&str>, lang: &str) -> Url {
    let mut url = Url::parse("https://music.youtube.com/").expect("fixed official URL");
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("authuser", authuser);
        query.append_pair("hl", language(lang));
        if let Some(page_id) = page_id.filter(|value| !value.is_empty()) {
            query.append_pair("pageId", page_id);
        }
    }
    url
}

#[derive(Debug, PartialEq, Eq)]
enum Navigation {
    Official,
    Browser,
    Blocked,
}

fn navigation(url: &Url) -> Navigation {
    if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Navigation::Blocked;
    }
    if url.port().is_none() && matches!(url.host_str(), Some("music.youtube.com" | "www.youtube.com" | "accounts.google.com" | "consent.youtube.com" | "consent.google.com" | "support.google.com")) {
        Navigation::Official
    } else {
        Navigation::Browser
    }
}

#[cfg(not(target_os = "android"))]
fn external_browser(url: Url) {
    if navigation(&url) != Navigation::Blocked
        && crate::diagnostics::open_external_https(url.as_ref()).is_err()
    {
        log::warn!("the official profile window could not open a browser link");
    }
}

#[cfg(not(target_os = "android"))]
fn window_identities() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    static IDENTITIES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> = std::sync::OnceLock::new();
    IDENTITIES.get_or_init(Default::default)
}

/// Only the application's main window can request this unprivileged official profile window.
/// It receives the ordinary WebView profile, never copied cookies, authorization headers or IPC grants.
#[tauri::command]
pub async fn account_service_open(
    app: AppHandle,
    auth: State<'_, Arc<Auth>>,
    action: Action,
    lang: String,
    caller: WebviewWindow,
) -> Result<(), String> {
    if caller.label() != "main" {
        return Err("account_service_main_window_only".into());
    }
    #[cfg(target_os = "android")]
    {
        let _ = (app, auth, action, lang);
        Err("account_service_desktop_only".into())
    }
    #[cfg(not(target_os = "android"))]
    {
        let authuser = auth.authuser();
        let page_id = auth.page_id();
        let label = action.label();
        let identity = serde_json::to_string(&(&authuser, &page_id, language(&lang))).map_err(|_| "account_service_failed")?;
        let same_identity = window_identities().lock().unwrap_or_else(|error| error.into_inner()).get(label) == Some(&identity);
        if let Some(window) = app.get_webview_window(label) {
            if same_identity {
                let _ = window.unminimize();
                window.show().map_err(|_| "account_service_failed")?;
                return window.set_focus().map_err(|_| "account_service_failed".into());
            }
            window.destroy().map_err(|_| "account_service_failed")?;
        }

        // No capability includes these labels or a remote origin. Tauri's remote ACL
        // denies all native commands, and this command also checks its injected caller.
        let window = crate::configure_secondary_webview(
            WebviewWindowBuilder::new(&app, label, WebviewUrl::External(initial_url(&authuser, page_id.as_deref(), &lang))),
        )
            .title(action.title(&lang))
            .inner_size(1100.0, 780.0)
            .min_inner_size(720.0, 560.0)
            .center()
            .focused(true)
            .initialization_script(BOOTSTRAP)
            .on_navigation(|url| match navigation(url) {
                Navigation::Official => true,
                Navigation::Browser => { external_browser(url.clone()); false }
                Navigation::Blocked => false,
            })
            .on_new_window(|url, _features| {
                external_browser(url);
                NewWindowResponse::Deny
            })
            .build()
            .map_err(|_| "account_service_failed")?;
        window_identities().lock().unwrap_or_else(|error| error.into_inner()).insert(label.into(), identity.clone());
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                let mut identities = window_identities().lock().unwrap_or_else(|error| error.into_inner());
                if identities.get(label) == Some(&identity) { identities.remove(label); }
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_is_the_only_supported_account_service() {
        assert_eq!(serde_json::from_str::<Action>("\"profile\"").unwrap(), Action::Profile);
        for invalid in ["\"upload\"", "\"transfer\"", "\"delete\"", "\"oauth\"", "\"Profile\"", "null"] { assert!(serde_json::from_str::<Action>(invalid).is_err()); }
        assert_eq!(Action::Profile.label(), "account-service-profile");
    }

    #[test]
    fn account_selection_is_encoded_in_an_official_url_without_credentials() {
        let url = initial_url("1&inject=wrong", Some("page/?#<&value"), "fr");
        assert_eq!(url.host_str(), Some("music.youtube.com"));
        assert_eq!(url.path(), "/");
        let query: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(query.len(), 3);
        assert_eq!(query.get("authuser").map(String::as_str), Some("1&inject=wrong"));
        assert_eq!(query.get("pageId").map(String::as_str), Some("page/?#<&value"));
        assert_eq!(query.get("hl").map(String::as_str), Some("fr"));
        assert!(url.username().is_empty());
        assert_eq!(url.password(), None);
        assert_eq!(initial_url("0", None, "<script>oops</script>").query_pairs().find(|(key, _)| key == "hl").unwrap().1, "en");
    }

    #[test]
    fn only_exact_official_https_hosts_remain_inside_the_webview() {
        for value in ["https://music.youtube.com/", "https://accounts.google.com/ServiceLogin", "https://support.google.com/youtube/"] {
            assert_eq!(navigation(&Url::parse(value).unwrap()), Navigation::Official);
        }
        for value in ["https://soundiiz.com/", "https://www.tunemymusic.com/", "https://music.youtube.com.evil.example/", "https://music.youtube.com:8443/"] {
            assert_eq!(navigation(&Url::parse(value).unwrap()), Navigation::Browser);
        }
        for value in ["http://music.youtube.com/", "tauri://localhost/", "seaow-probe://identity/0/none", "javascript:alert(1)", "file:///C:/private", "https://user:pass@music.youtube.com/"] {
            assert_eq!(navigation(&Url::parse(value).unwrap()), Navigation::Blocked);
        }
    }

    #[test]
    fn profile_titles_and_locale_are_fixed() {
        assert_eq!(Action::Profile.title("fr"), "YouTube Music · Mon profil");
        assert_eq!(Action::Profile.title("en"), "YouTube Music · My profile");
        assert_eq!(Action::Profile.title("</script><script>oops</script>"), "YouTube Music · My profile");
        assert_eq!(language("unknown"), "en");
    }

    #[test]
    fn remote_account_windows_have_no_capability_or_remote_ipc_grant() {
        let capabilities: serde_json::Value = serde_json::from_str(include_str!("../../capabilities/default.json")).unwrap();
        assert!(capabilities.get("remote").is_none());
        let windows = capabilities["windows"].as_array().unwrap();
        assert!(!windows.iter().any(|window| window.as_str().is_some_and(|label| label == Action::Profile.label() || label == "*")));
    }
}
