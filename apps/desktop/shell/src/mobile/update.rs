//! Over-the-Air (OTA) APK updater for Seaow Music Mobile (Android).
//!
//! Queries `https://cdn.seaow.com/updates/android/latest.json` (served from self-hosted GCP `seaow`
//! with legacy alias `music.seaow.com`) and compares both semantic version and APK SHA-256 digest
//! so that both version bumps (`1.0.0` -> `1.0.1`) and same-version rebuilds (`1.0.0` with a
//! new APK digest) are detected without ever offering a redundant update once installed.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, WebviewWindow};

use crate::require_main_window;

const ANDROID_MANIFEST_URL: &str = "https://cdn.seaow.com/updates/android/latest.json";
const FALLBACK_MANIFEST_URL: &str = "https://cdn.seaow.com/updates/release/latest.json";
const PINNED_UPDATE_HOSTS: &[&str] = &["cdn.seaow.com", "music.seaow.com"];
const PINNED_ANDROID_PATH_PREFIX: &str = "/updates/android/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MobileUpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub download_url: String,
    pub sha256: Option<String>,
    pub pub_date: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AndroidPlatformEntry {
    pub url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AndroidUpdateManifest {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub pub_date: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub platforms: HashMap<String, AndroidPlatformEntry>,
}

fn parse_semver(v: &str) -> Option<semver::Version> {
    let clean = v.trim().strip_prefix('v').unwrap_or(v.trim());
    let mut version = semver::Version::parse(clean).ok()?;
    // Build metadata does not affect precedence; APK hashes identify rebuilds.
    version.build = semver::BuildMetadata::EMPTY;
    Some(version)
}

fn normalize_sha256(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(trimmed.to_ascii_lowercase())
    } else {
        None
    }
}

fn is_valid_apk_https_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url.trim()) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed
            .host_str()
            .is_some_and(|h| PINNED_UPDATE_HOSTS.iter().any(|allowed| h.eq_ignore_ascii_case(allowed)))
        && parsed.port().is_none()
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.fragment().is_none()
        && parsed.path().starts_with(PINNED_ANDROID_PATH_PREFIX)
        && !parsed.path().contains("..")
        && parsed.path().to_ascii_lowercase().ends_with(".apk")
}

/// Evaluates whether `manifest` offers a newer Android APK than the currently installed build.
pub fn evaluate_manifest(
    manifest: &AndroidUpdateManifest,
    current_version: &str,
    installed_sha256: Option<&str>,
) -> Option<MobileUpdateInfo> {
    let platform_entry = manifest
        .platforms
        .get("android-arm64")
        .or_else(|| manifest.platforms.get("android-aarch64"))
        .or_else(|| manifest.platforms.get("android"));

    let download_url = platform_entry
        .map(|p| p.url.trim().to_owned())
        .or_else(|| manifest.url.as_ref().map(|u| u.trim().to_owned()))?;

    if !is_valid_apk_https_url(&download_url) {
        return None;
    }

    // A combined manifest can describe a different artifact at its top level.
    // Never associate that artifact's checksum or size with the Android URL.
    let top_level_matches = manifest.url.as_deref().map(str::trim) == Some(download_url.as_str());
    let raw_sha256 = platform_entry
        .and_then(|p| p.sha256.as_deref())
        .or_else(|| top_level_matches.then_some(manifest.sha256.as_deref()).flatten());
    let remote_sha256 = normalize_sha256(raw_sha256);
    if raw_sha256.is_some() && remote_sha256.is_none() {
        return None;
    }
    let size = platform_entry
        .and_then(|p| p.size)
        .or_else(|| top_level_matches.then_some(manifest.size).flatten());

    let local_sha256 = normalize_sha256(installed_sha256);

    let remote_ver = parse_semver(&manifest.version)?;
    let local_ver = parse_semver(current_version)?;

    // Never offer a version downgrade.
    if remote_ver < local_ver {
        return None;
    }

    // If the installed APK's SHA-256 already matches the remote APK's SHA-256, we are up to date.
    if let (Some(ref r_sha), Some(ref l_sha)) = (&remote_sha256, &local_sha256) {
        if r_sha == l_sha {
            return None;
        }
    }

    // If the version is the same, only offer an update when both digests are known and differ.
    if remote_ver == local_ver && (remote_sha256.is_none() || local_sha256.is_none()) {
        return None;
    }

    let notes = manifest
        .notes
        .as_ref()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    Some(MobileUpdateInfo {
        version: manifest.version.trim().to_owned(),
        notes,
        download_url,
        sha256: remote_sha256,
        pub_date: manifest.pub_date.clone(),
        size,
    })
}

async fn fetch_manifest(client: &reqwest::Client, base_url: &str) -> Result<Option<AndroidUpdateManifest>, String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let url = format!("{base_url}?t={ts}");

    for attempt in 0..3 {
        let resp = client
            .get(&url)
            .header(reqwest::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate")
            .header(reqwest::header::PRAGMA, "no-cache")
            .send()
            .await;

        match resp {
            Ok(r) => {
                if r.status() == reqwest::StatusCode::NOT_FOUND {
                    return Ok(None);
                }
                if r.status().is_server_error() && attempt + 1 < 3 {
                    tokio::time::sleep(Duration::from_millis(300 * (1 << attempt))).await;
                    continue;
                }
                if !r.status().is_success() {
                    return Err(format!("HTTP {}", r.status()));
                }
                let parsed = r
                    .json::<AndroidUpdateManifest>()
                    .await
                    .map_err(|e| format!("invalid manifest json: {e}"))?;
                return Ok(Some(parsed));
            }
            Err(e) => {
                if attempt + 1 < 3 {
                    log::warn!("mobile update check transient error (attempt {}): {e}; retrying...", attempt + 1);
                    tokio::time::sleep(Duration::from_millis(300 * (1 << attempt))).await;
                    continue;
                }
                return Err(e.to_string());
            }
        }
    }
    Err("mobile_update_check_failed".to_owned())
}

/// Checks `https://cdn.seaow.com/updates/android/latest.json` for a newer
/// signed Android APK.
#[tauri::command]
pub async fn mobile_update_check(
    window: WebviewWindow,
    app: AppHandle,
    current_version: Option<String>,
    installed_sha256: Option<String>,
) -> Result<Option<MobileUpdateInfo>, String> {
    require_main_window(&window)?;
    let effective_version = current_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            app.config()
                .version
                .clone()
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned())
        });

    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .user_agent("SeaowMusic-Android-Updater/1.0")
        .build()
        .map_err(|e| e.to_string())?;

    if let Some(manifest) = fetch_manifest(&client, ANDROID_MANIFEST_URL).await? {
        if let Some(info) = evaluate_manifest(&manifest, &effective_version, installed_sha256.as_deref()) {
            return Ok(Some(info));
        }
        return Ok(None);
    }

    if let Some(fallback) = fetch_manifest(&client, FALLBACK_MANIFEST_URL).await? {
        return Ok(evaluate_manifest(
            &fallback,
            &effective_version,
            installed_sha256.as_deref(),
        ));
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn sample_manifest(version: &str, sha: Option<&str>) -> AndroidUpdateManifest {
        let mut platforms = HashMap::new();
        platforms.insert(
            "android-arm64".to_owned(),
            AndroidPlatformEntry {
                url: "https://cdn.seaow.com/updates/android/SeaowMusic_latest_arm64.apk".to_owned(),
                sha256: sha.map(ToOwned::to_owned),
                size: Some(42_000_000),
            },
        );
        AndroidUpdateManifest {
            version: version.to_owned(),
            notes: Some("Correctifs mobile & OTA".to_owned()),
            pub_date: Some("2026-12-05T02:30:00Z".to_owned()),
            url: None,
            sha256: None,
            size: None,
            platforms,
        }
    }

    #[test]
    fn detects_newer_semver_version() {
        let manifest = sample_manifest("1.0.1", Some(SHA_B));
        let res = evaluate_manifest(&manifest, "1.0.0", Some(SHA_A)).expect("should detect update");
        assert_eq!(res.version, "1.0.1");
        assert_eq!(res.sha256.as_deref(), Some(SHA_B));
        assert_eq!(
            res.download_url,
            "https://cdn.seaow.com/updates/android/SeaowMusic_latest_arm64.apk"
        );
    }

    #[test]
    fn rejects_older_semver_version() {
        let manifest = sample_manifest("1.0.0", Some(SHA_B));
        assert!(evaluate_manifest(&manifest, "1.0.1", Some(SHA_A)).is_none());
    }

    #[test]
    fn detects_same_version_when_apk_sha256_differs() {
        let manifest = sample_manifest("1.0.0", Some(SHA_B));
        let res = evaluate_manifest(&manifest, "1.0.0", Some(SHA_A))
            .expect("should detect rebuilt APK with new SHA-256");
        assert_eq!(res.version, "1.0.0");
        assert_eq!(res.sha256.as_deref(), Some(SHA_B));
    }

    #[test]
    fn returns_none_when_same_apk_sha256_is_already_installed() {
        let manifest = sample_manifest("1.0.0", Some(SHA_A));
        assert!(evaluate_manifest(&manifest, "1.0.0", Some(&SHA_A.to_ascii_uppercase())).is_none());
        // Even if version string in manifest was bumped, if the exact APK is already installed, skip
        let bumped = sample_manifest("1.0.1", Some(SHA_A));
        assert!(evaluate_manifest(&bumped, "1.0.0", Some(SHA_A)).is_none());
    }

    #[test]
    fn returns_none_for_same_version_without_sha256() {
        let manifest = sample_manifest("1.0.0", None);
        assert!(evaluate_manifest(&manifest, "1.0.0", Some(SHA_A)).is_none());
        let manifest_with_sha = sample_manifest("1.0.0", Some(SHA_B));
        assert!(evaluate_manifest(&manifest_with_sha, "1.0.0", None).is_none());
        assert!(evaluate_manifest(&manifest_with_sha, "1.0.0", Some("")).is_none());
    }

    #[test]
    fn supports_top_level_url_and_rejects_non_https_or_non_apk() {
        let top_level = AndroidUpdateManifest {
            version: "1.0.1".to_owned(),
            notes: None,
            pub_date: None,
            url: Some("https://music.seaow.com/updates/android/SeaowMusic_latest_arm64.apk?v=1.0.1&sha=bbbbbbbbbbbb".to_owned()),
            sha256: Some(SHA_B.to_owned()),
            size: Some(40_000_000),
            platforms: HashMap::new(),
        };
        assert!(evaluate_manifest(&top_level, "1.0.0", None).is_some());

        let insecure = AndroidUpdateManifest {
            url: Some("http://music.seaow.com/updates/android/SeaowMusic_latest_arm64.apk".to_owned()),
            ..top_level.clone()
        };
        assert!(evaluate_manifest(&insecure, "1.0.0", None).is_none());

        let foreign = AndroidUpdateManifest {
            url: Some("https://evil.example/updates/android/SeaowMusic_latest_arm64.apk".to_owned()),
            ..top_level.clone()
        };
        assert!(evaluate_manifest(&foreign, "1.0.0", None).is_none());

        let non_apk = AndroidUpdateManifest {
            url: Some("https://music.seaow.com/updates/release/SeaowMusic-Setup.exe".to_owned()),
            ..top_level
        };
        assert!(evaluate_manifest(&non_apk, "1.0.0", None).is_none());
    }

    #[test]
    fn rejects_malformed_apk_urls_and_embedded_credentials() {
        for url in [
            "https://.apk",
            "https://music.seaow.com:invalid/updates/android/update.apk",
            "https://user:password@music.seaow.com/updates/android/update.apk",
            "https://music.seaow.com/updates/android/update.apk#download",
            "https://music.seaow.com/updates/android/../evil.apk",
            "https://music.seaow.com/other/update.apk",
        ] {
            assert!(!is_valid_apk_https_url(url), "accepted {url}");
        }
    }

    #[test]
    fn keeps_checksum_and_size_bound_to_the_selected_apk() {
        let mut manifest = sample_manifest("1.0.1", None);
        manifest.url = Some("https://music.seaow.com/desktop.exe".to_owned());
        manifest.sha256 = Some(SHA_A.to_owned());
        manifest.size = Some(123);
        manifest.platforms.get_mut("android-arm64").unwrap().size = None;
        let info = evaluate_manifest(&manifest, "1.0.0", Some(SHA_A)).unwrap();
        assert_eq!(info.sha256, None);
        assert_eq!(info.size, None);

        manifest.url = Some(info.download_url);
        manifest.sha256 = Some(SHA_B.to_owned());
        let info = evaluate_manifest(&manifest, "1.0.0", Some(SHA_A)).unwrap();
        assert_eq!(info.sha256.as_deref(), Some(SHA_B));
        assert_eq!(info.size, Some(123));
    }

    #[test]
    fn rejects_invalid_checksum_instead_of_silently_disabling_verification() {
        for checksum in ["", "not-a-checksum", &"g".repeat(64)] {
            let manifest = sample_manifest("1.0.9", Some(checksum));
            assert!(evaluate_manifest(&manifest, "1.0.8", Some(SHA_A)).is_none());
        }
    }

    #[test]
    fn compares_prerelease_precedence_without_treating_it_as_a_rebuild() {
        let prerelease = sample_manifest("1.0.9-beta.1", Some(SHA_B));
        assert!(evaluate_manifest(&prerelease, "1.0.9", Some(SHA_A)).is_none());
        let stable = sample_manifest("1.0.9", Some(SHA_B));
        assert!(evaluate_manifest(&stable, "1.0.9-beta.1", None).is_some());
        let numeric_prerelease = sample_manifest("1.0.9-beta.10", None);
        assert!(evaluate_manifest(&numeric_prerelease, "1.0.9-beta.2", None).is_some());
    }

    #[test]
    fn rejects_malformed_versions_and_ignores_build_metadata_precedence() {
        for version in ["1.0.9.1", "vv1.0.9", "01.0.9", "1.0.9-", "1.0.9+", "1.0.9-beta..1"] {
            assert!(evaluate_manifest(&sample_manifest(version, Some(SHA_B)), "1.0.8", None).is_none());
        }
        let manifest = sample_manifest("v1.0.9+build.2", None);
        assert!(evaluate_manifest(&manifest, "1.0.9+build.1", None).is_none());
        assert!(evaluate_manifest(&manifest, "1.0.8", None).is_some());
    }
}
