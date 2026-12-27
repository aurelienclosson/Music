//! Pure-Rust Minisign-verified Shadow Updater for single-banner `Seaow/<channel>/bin` updates.
//!
//! Enforces cryptographic Minisign verification against the official Seaow Desktop public key
//! (`SEAOW_DESKTOP_MINISIGN_PUBKEY_B64`), HTTPS host pinning (`cdn.seaow.com` / `music.seaow.com`),
//! SemVer upgrade monotonicity, SHA-256 digest verification, and strict `Seaow/<channel>/bin`
//! confinement via `staging` (excluding legacy `deno` and `yt-dlp` external binaries).

pub mod staging;
pub mod trampoline;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::storage::StorageBanner;

pub use staging::{
    stage_verified_shadow_update_for_channel, verify_installed_shadow_binary_with_key,
};
pub use trampoline::{
    maybe_delegate_to_shadow_bin, spawn_verified_shadow_update, wait_for_previous_instance,
};

/// Official Seaow Desktop Minisign public key (`481DFBE96ADEDA3F`, matches `tauri.conf.json` & `shadow.rs`).
pub const SEAOW_DESKTOP_MINISIGN_PUBKEY_B64: &str =
    "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDQ4MURGQkU5NkFERURBM0YKUldRLzJ0NXE2ZnNkU1BOYWFEVU8raGRMdDlHcXpBSjBvK0lCcURPUEozck95ZkVJbWtLY1p5NGQK";

pub const ALLOWED_UPDATE_HOSTS: [&str; 2] = ["cdn.seaow.com", "music.seaow.com"];

/// Structured updater verification and staging failure reasons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdaterError {
    EmptyBinaryPayload,
    InvalidPublicKey,
    InvalidSignatureEncoding,
    SignatureMismatch,
    InvalidVersion(String),
    DowngradeOrSameVersion { current: String, candidate: String },
    Sha256Mismatch { expected: String, actual: String },
    InvalidSha256Format,
    UnpinnedUpdateUrl(String),
    ForbiddenLegacyArtifact(String),
    UnconfinedStagingPath(String),
    MissingPlatformArtifact(String),
    Io(String),
}

impl std::fmt::Display for UpdaterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyBinaryPayload => write!(f, "empty binary update payload"),
            Self::InvalidPublicKey => write!(f, "invalid Minisign updater public key"),
            Self::InvalidSignatureEncoding => write!(f, "invalid Minisign signature encoding"),
            Self::SignatureMismatch => write!(f, "Minisign binary signature verification failed"),
            Self::InvalidVersion(v) => write!(f, "invalid semantic version: {v}"),
            Self::DowngradeOrSameVersion { current, candidate } => {
                write!(f, "refusing non-newer version {candidate} (installed {current})")
            }
            Self::Sha256Mismatch { expected, actual } => {
                write!(f, "SHA-256 digest mismatch (expected {expected}, got {actual})")
            }
            Self::InvalidSha256Format => write!(f, "invalid 64-character hex SHA-256 digest"),
            Self::UnpinnedUpdateUrl(u) => write!(f, "refusing unpinned update URL: {u}"),
            Self::ForbiddenLegacyArtifact(name) => {
                write!(f, "forbidden legacy external helper rejected: {name}")
            }
            Self::UnconfinedStagingPath(p) => {
                write!(f, "shadow staging path escapes Seaow/<channel>/bin: {p}")
            }
            Self::MissingPlatformArtifact(p) => write!(f, "no manifest artifact for platform {p}"),
            Self::Io(msg) => write!(f, "updater I/O error: {msg}"),
        }
    }
}

impl std::error::Error for UpdaterError {}

/// Per-platform signed binary entry inside `https://cdn.seaow.com/updates/<channel>/latest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformArtifactEntry {
    pub signature: String,
    pub url: String,
    #[serde(default)]
    pub sha256: Option<String>,
}

/// Canonical Seaow Desktop `latest.json` update manifest schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopUpdateManifest {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub pub_date: Option<String>,
    pub platforms: BTreeMap<String, PlatformArtifactEntry>,
}

/// Parsed SemVer 2.0 release triple with optional pre-release tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Option<String>,
}

impl ParsedSemVer {
    pub fn parse(raw: &str) -> Result<Self, UpdaterError> {
        let trimmed = raw.trim().trim_start_matches('v');
        if trimmed.is_empty() {
            return Err(UpdaterError::InvalidVersion(raw.to_owned()));
        }
        let without_build = trimmed.split('+').next().unwrap_or(trimmed);
        let (core, prerelease) = match without_build.split_once('-') {
            Some((c, pre)) if !pre.is_empty() => (c, Some(pre.to_owned())),
            Some(_) => return Err(UpdaterError::InvalidVersion(raw.to_owned())),
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| UpdaterError::InvalidVersion(raw.to_owned()))?;
        let minor = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| UpdaterError::InvalidVersion(raw.to_owned()))?;
        let patch = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| UpdaterError::InvalidVersion(raw.to_owned()))?;
        if parts.next().is_some() {
            return Err(UpdaterError::InvalidVersion(raw.to_owned()));
        }
        Ok(Self {
            major,
            minor,
            patch,
            prerelease,
        })
    }
}

impl Ord for ParsedSemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)) {
            Ordering::Equal => match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            },
            non_eq => non_eq,
        }
    }
}

impl PartialOrd for ParsedSemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Returns `true` strictly when `candidate` is newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> Result<bool, UpdaterError> {
    let cur = ParsedSemVer::parse(current)?;
    let cand = ParsedSemVer::parse(candidate)?;
    Ok(cand > cur)
}

/// Computes lowercase 64-character hexadecimal SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

/// Verifies `bytes` against a 64-char hex SHA-256 digest using constant-time byte comparison.
pub fn verify_sha256_digest(bytes: &[u8], expected_hex: &str) -> Result<String, UpdaterError> {
    let normalized = expected_hex.trim().to_ascii_lowercase();
    if normalized.len() != 64
        || !normalized
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(UpdaterError::InvalidSha256Format);
    }
    let actual = sha256_hex(bytes);
    let diff = actual
        .as_bytes()
        .iter()
        .zip(normalized.as_bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b));
    if diff != 0 {
        return Err(UpdaterError::Sha256Mismatch {
            expected: normalized,
            actual,
        });
    }
    Ok(actual)
}

/// Builds the canonical HTTPS manifest URL for a release channel (`release`, `beta`, `nightly`, `ptb`, `canary`).
pub fn manifest_endpoint_url(channel: crate::storage::ReleaseChannel) -> String {
    let slug = match channel {
        crate::storage::ReleaseChannel::Release => "release",
        crate::storage::ReleaseChannel::Beta => "beta",
        crate::storage::ReleaseChannel::Nightly => "nightly",
        crate::storage::ReleaseChannel::Ptb => "ptb",
        crate::storage::ReleaseChannel::Canary => "canary",
    };
    format!("https://cdn.seaow.com/updates/{slug}/latest.json")
}

/// Returns the manifest platform key for the running OS/architecture.
pub const fn current_platform_key() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x86_64"
    }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    {
        "linux-x86_64"
    }
}

/// Pins update download URLs strictly to `https://{cdn,music}.seaow.com/updates/...`.
pub fn is_pinned_update_url(raw_url: &str) -> bool {
    let trimmed = raw_url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.contains('\\')
        || trimmed.contains('%')
        || trimmed.contains("..")
    {
        return false;
    }
    let Ok(url) = reqwest::Url::parse(trimmed) else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.path().starts_with("/updates/")
        && url.host_str().is_some_and(|h| {
            ALLOWED_UPDATE_HOSTS
                .iter()
                .any(|allowed| h.eq_ignore_ascii_case(allowed))
        })
}

fn decode_minisign_pubkey(pubkey_input: &str) -> Result<PublicKey, UpdaterError> {
    let trimmed = pubkey_input.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return Err(UpdaterError::InvalidPublicKey);
    }
    if trimmed.starts_with("untrusted comment:") {
        return PublicKey::decode(trimmed).map_err(|_| UpdaterError::InvalidPublicKey);
    }
    if let Ok(pk) = PublicKey::from_base64(trimmed) {
        return Ok(pk);
    }
    let decoded = STANDARD
        .decode(trimmed)
        .map_err(|_| UpdaterError::InvalidPublicKey)?;
    let ascii = std::str::from_utf8(&decoded).map_err(|_| UpdaterError::InvalidPublicKey)?;
    PublicKey::decode(ascii.trim()).map_err(|_| UpdaterError::InvalidPublicKey)
}

fn decode_minisign_signature(sig_input: &str) -> Result<Signature, UpdaterError> {
    let trimmed = sig_input.trim();
    if trimmed.is_empty() || trimmed.len() > 8192 {
        return Err(UpdaterError::InvalidSignatureEncoding);
    }
    if trimmed.starts_with("untrusted comment:") {
        return Signature::decode(trimmed).map_err(|_| UpdaterError::InvalidSignatureEncoding);
    }
    let decoded = STANDARD
        .decode(trimmed)
        .map_err(|_| UpdaterError::InvalidSignatureEncoding)?;
    let ascii = std::str::from_utf8(&decoded).map_err(|_| UpdaterError::InvalidSignatureEncoding)?;
    Signature::decode(ascii.trim()).map_err(|_| UpdaterError::InvalidSignatureEncoding)
}

/// Cryptographically verifies a native binary against the official Seaow Minisign public key.
pub fn verify_native_binary_signature(
    bytes: &[u8],
    signature_text: &str,
) -> Result<(), UpdaterError> {
    verify_native_binary_signature_with_key(bytes, signature_text, SEAOW_DESKTOP_MINISIGN_PUBKEY_B64)
}

/// Cryptographically verifies `bytes` against a Minisign detached signature and explicit public key.
pub fn verify_native_binary_signature_with_key(
    bytes: &[u8],
    signature_text: &str,
    pubkey_text: &str,
) -> Result<(), UpdaterError> {
    if bytes.is_empty() {
        return Err(UpdaterError::EmptyBinaryPayload);
    }
    let key = decode_minisign_pubkey(pubkey_text)?;
    let signature = decode_minisign_signature(signature_text)?;
    key.verify(bytes, &signature, true)
        .map_err(|_| UpdaterError::SignatureMismatch)
}

/// Validates a parsed `DesktopUpdateManifest` for `platform_key`, supporting cross-channel
/// switches (`installed_channel != target_channel`) alongside same-channel SemVer monotonicity.
pub fn evaluate_manifest_for_platform_with_channel(
    manifest: &DesktopUpdateManifest,
    current_version: &str,
    installed_channel: crate::storage::ReleaseChannel,
    target_channel: crate::storage::ReleaseChannel,
    platform_key: &str,
) -> Result<Option<PlatformArtifactEntry>, UpdaterError> {
    let cross_channel = installed_channel.canonical_slug() != target_channel.canonical_slug();
    if !cross_channel && !is_newer_version(current_version, &manifest.version)? {
        return Ok(None);
    }
    let entry = manifest
        .platforms
        .get(platform_key)
        .ok_or_else(|| UpdaterError::MissingPlatformArtifact(platform_key.to_owned()))?;
    if !is_pinned_update_url(&entry.url) {
        return Err(UpdaterError::UnpinnedUpdateUrl(entry.url.clone()));
    }
    decode_minisign_signature(&entry.signature)?;
    Ok(Some(entry.clone()))
}

/// Outcome returned to `Settings -> About -> Check for updates`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteUpdateOutcome {
    UpToDate(String),
    Available {
        version: String,
        url: String,
        staged_ready: bool,
    },
    OfflineVerified(String),
}

/// Fetches `https://cdn.seaow.com/updates/<target_channel>/latest.json`, verifies pinned URLs,
/// and stages verified signed native shadow updates into `Seaow/<channel>/bin`.
pub async fn check_remote_updates(
    banner: StorageBanner,
    current_version: &str,
    target_channel: crate::storage::ReleaseChannel,
) -> RemoteUpdateOutcome {
    let endpoint = manifest_endpoint_url(target_channel);
    let cross_channel = banner.channel.canonical_slug() != target_channel.canonical_slug();
    let Ok(client) = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .https_only(true)
        .build()
    else {
        return RemoteUpdateOutcome::OfflineVerified(current_version.to_owned());
    };

    let Ok(resp) = client
        .get(&endpoint)
        .header("Cache-Control", "no-cache")
        .timeout(Duration::from_secs(20))
        .send()
        .await
    else {
        return RemoteUpdateOutcome::OfflineVerified(current_version.to_owned());
    };
    if !resp.status().is_success() {
        return RemoteUpdateOutcome::UpToDate(current_version.to_owned());
    }
    let Ok(manifest) = resp.json::<DesktopUpdateManifest>().await else {
        return RemoteUpdateOutcome::UpToDate(current_version.to_owned());
    };

    match evaluate_manifest_for_platform_with_channel(
        &manifest,
        current_version,
        banner.channel,
        target_channel,
        current_platform_key(),
    ) {
        Ok(Some(entry)) => {
            let mut staged_ready = false;
            if let Ok(dl) = client
                .get(&entry.url)
                .timeout(Duration::from_secs(15 * 60))
                .send()
                .await
            {
                if dl.status().is_success() {
                    if let Ok(bytes) = dl.bytes().await {
                        if let Ok(staged) = stage_verified_shadow_update_for_channel(
                            &banner,
                            current_version,
                            &manifest.version,
                            &bytes,
                            &entry.signature,
                            entry.sha256.as_deref(),
                            None,
                            cross_channel,
                        ) {
                            staged_ready = true;
                            log::info!(
                                "Staged verified shadow update v{} ({})",
                                staged.version,
                                staged.sha256
                            );
                        }
                    }
                }
            }
            RemoteUpdateOutcome::Available {
                version: manifest.version,
                url: entry.url,
                staged_ready,
            }
        }
        _ => RemoteUpdateOutcome::UpToDate(current_version.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::staging::{
        is_allowed_companion_library, stage_verified_shadow_update_with_key,
        stage_verified_shadow_update_with_key_for_channel, FORBIDDEN_LEGACY_BINARIES,
    };
    use super::*;
    use crate::storage::ReleaseChannel;
    use std::fs;

    const TEST_MINISIGN_PUBKEY_B64: &str =
        "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDUzNDU0MTRGMDAwMTAwMDAKUldSVFJVRlBBQUVBQUsvZ1h1cXBMZ0x6WjYyTEtoQ3pPZ3VTOUc5VDJJaTNJQkJNcmFJd2RNSjMK";
    const TEST_SIGNED_PAYLOAD_B64: &str =
        "eyJzY2hlbWEiOjEsInBhY2thZ2UiOiJjb20uc2Vhb3cubXVzaWMiLCJjaGFubmVsIjoiYW5kcm9pZC11aS1zdGFibGUiLCJyZWxlYXNlSWQiOiJ0ZXN0LXJlbGVhc2UtMSIsInNlcXVlbmNlIjoxLCJ1aVZlcnNpb24iOiIxLjAuMSIsIm5hdGl2ZUFwaSI6MSwibWluTmF0aXZlVmVyc2lvbkNvZGUiOjEwMDAwMDAsIm1heE5hdGl2ZVZlcnNpb25Db2RlIjoxMDAwMDAwLCJyZXF1aXJlZENhcGFiaWxpdGllcyI6WyJzZWFvdy11aS12MSJdLCJhc3NldE9yaWdpbiI6Imh0dHA6Ly90YXVyaS5sb2NhbGhvc3QiLCJlbnRyeSI6ImluZGV4Lmh0bWwiLCJmaWxlcyI6W3sicGF0aCI6ImluZGV4Lmh0bWwiLCJzaXplIjo0LCJzaGEyNTYiOiI5Zjg2ZDA4MTg4NGM3ZDY1OWEyZmVhYTBjNTVhZDAxNWEzYmY0ZjFiMmIwYjgyMmNkMTVkNmMxNWIwZjAwYTA4In0seyJwYXRoIjoiX2FwcC9hcHAuanMiLCJzaXplIjo3LCJzaGEyNTYiOiI0ZjU2MDQ1YzI5NTYxN2QwOTQ4NDNkYWY0NmEwYjY2NjQ3MmQ1NjEzZDIzMmI5ZmUzMDIyMjQyNDhlZDRkMzYyIn1dLCJ0b3RhbFNpemUiOjExfQ==";
    const TEST_VALID_SIG_B64: &str =
        "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHNlYW93IHRlc3Qga2V5ClJVUlRSVUZQQUFFQUFMOHhBZklub3RNN2pkcnB4ajF0S0ovWndMZTdUQUl6ay9mb0Eva1cxWG1kb2RSUm82QVBxWlRRaHAwaHlzMnIrNmR0THJNQ1kyWG1yMitoNStqSDFRcz0KdHJ1c3RlZCBjb21tZW50OiB0aW1lc3RhbXA6MTc5MzA0MzUzMAlmaWxlOm1hbmlmZXN0LTEuanNvbgpRSTJ3NVpOSHZOOTZKS1c0WlBOWFBTK2JyWmREZmgyZ2ZjNW9jOWo2cDM0K0N0OWI1OWJWRTJtbzNqM3NMaXVlVHlvdklCOXBnMzRleEduczRwV1FDdz09Cg==";

    #[test]
    fn minisign_verification_accepts_authentic_signature_and_rejects_tampered_bytes_or_wrong_key() {
        assert!(decode_minisign_pubkey(SEAOW_DESKTOP_MINISIGN_PUBKEY_B64).is_ok());

        let payload = STANDARD.decode(TEST_SIGNED_PAYLOAD_B64).unwrap();
        assert!(verify_native_binary_signature_with_key(
            &payload,
            TEST_VALID_SIG_B64,
            TEST_MINISIGN_PUBKEY_B64
        )
        .is_ok());

        assert_eq!(
            verify_native_binary_signature(&payload, TEST_VALID_SIG_B64),
            Err(UpdaterError::SignatureMismatch)
        );

        let mut tampered = payload.clone();
        tampered[0] ^= 0x01;
        assert_eq!(
            verify_native_binary_signature_with_key(
                &tampered,
                TEST_VALID_SIG_B64,
                TEST_MINISIGN_PUBKEY_B64
            ),
            Err(UpdaterError::SignatureMismatch)
        );
    }

    #[test]
    fn shadow_staging_confines_to_seaow_channel_bin_and_strictly_excludes_deno_and_ytdlp() {
        let root = std::env::temp_dir().join(format!("seaow_shadow_stage_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Ptb);
        banner.ensure_directories().unwrap();

        let pkg_dir = root.join("incoming_pkg");
        fs::create_dir_all(&pkg_dir).unwrap();
        fs::write(pkg_dir.join("libmpv-2.dll"), b"mpv-dll-v2").unwrap();
        fs::write(pkg_dir.join("libmpv.so.2"), b"mpv-so-v2").unwrap();
        fs::write(pkg_dir.join("deno.exe"), b"legacy-deno").unwrap();
        fs::write(pkg_dir.join("deno"), b"legacy-deno-unix").unwrap();
        fs::write(pkg_dir.join("yt-dlp.exe"), b"legacy-ytdlp").unwrap();
        fs::write(pkg_dir.join("yt-dlp"), b"legacy-ytdlp-unix").unwrap();

        fs::create_dir_all(banner.bin_dir()).unwrap();
        fs::write(banner.bin_dir().join("deno"), b"stale").unwrap();
        fs::write(banner.bin_dir().join("yt-dlp.exe"), b"stale").unwrap();

        let payload = STANDARD.decode(TEST_SIGNED_PAYLOAD_B64).unwrap();
        let digest = sha256_hex(&payload);

        assert!(matches!(
            stage_verified_shadow_update_with_key(
                &banner,
                "1.0.8",
                "1.0.8",
                &payload,
                TEST_VALID_SIG_B64,
                Some(&digest),
                Some(&pkg_dir),
                TEST_MINISIGN_PUBKEY_B64,
            ),
            Err(UpdaterError::DowngradeOrSameVersion { .. })
        ));

        let receipt = stage_verified_shadow_update_with_key(
            &banner,
            "1.0.8",
            "1.0.9",
            &payload,
            TEST_VALID_SIG_B64,
            Some(&digest),
            Some(&pkg_dir),
            TEST_MINISIGN_PUBKEY_B64,
        )
        .expect("valid signed update should stage cleanly");

        assert!(banner.is_confined_path(&receipt.binary_path));
        assert!(receipt.binary_path.is_file());
        assert_eq!(receipt.synced_companions.len(), 2);
        assert!(receipt.signature_path.is_file());
        assert!(banner.bin_dir().join("libmpv-2.dll").is_file());
        assert!(banner.bin_dir().join("libmpv.so.2").is_file());

        for forbidden in FORBIDDEN_LEGACY_BINARIES {
            assert!(!is_allowed_companion_library(forbidden));
            assert!(
                !banner.bin_dir().join(forbidden).exists(),
                "forbidden legacy binary {forbidden} must never exist in Seaow/<channel>/bin"
            );
        }

        assert_eq!(
            verify_installed_shadow_binary_with_key(&banner, "1.0.8", TEST_MINISIGN_PUBKEY_B64),
            Some(receipt.binary_path.clone())
        );
        fs::write(&receipt.binary_path, b"corrupted-unsigned-bytes").unwrap();
        assert_eq!(
            verify_installed_shadow_binary_with_key(&banner, "1.0.8", TEST_MINISIGN_PUBKEY_B64),
            None
        );
        assert!(!receipt.binary_path.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn url_pinning_and_semver_ordering_reject_untrusted_hosts_and_downgrades() {
        assert!(is_pinned_update_url(
            "https://cdn.seaow.com/updates/ptb/1.0.9/seaowmusic"
        ));
        assert!(is_pinned_update_url(
            "https://music.seaow.com/updates/release/latest.json"
        ));
        assert!(!is_pinned_update_url(
            "http://cdn.seaow.com/updates/release/latest.json"
        ));
        assert!(!is_pinned_update_url(
            "https://evil.example/updates/release/latest.json"
        ));
        assert!(!is_pinned_update_url(
            "https://cdn.seaow.com:8443/updates/release/latest.json"
        ));

        assert!(is_newer_version("1.0.8", "1.0.9").unwrap());
        assert!(is_newer_version("1.0.9-rc.1", "1.0.9").unwrap());
        assert!(!is_newer_version("1.0.9", "1.0.9-rc.1").unwrap());
        assert!(!is_newer_version("1.0.9", "1.0.8").unwrap());
    }

    #[test]
    fn cross_channel_shadow_switch_stages_and_verifies_even_at_equal_or_lower_semver() {
        let root = std::env::temp_dir().join(format!("seaow_cross_channel_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let banner = StorageBanner::sandboxed(&root, ReleaseChannel::Nightly);
        banner.ensure_directories().unwrap();

        let payload = STANDARD.decode(TEST_SIGNED_PAYLOAD_B64).unwrap();
        let digest = sha256_hex(&payload);
        let receipt = stage_verified_shadow_update_with_key_for_channel(
            &banner,
            "2.4.11-nightly.1",
            "2.4.10",
            &payload,
            TEST_VALID_SIG_B64,
            Some(&digest),
            None,
            TEST_MINISIGN_PUBKEY_B64,
            true,
        )
        .expect("verified cross-channel switch must stage cleanly");

        assert_eq!(
            verify_installed_shadow_binary_with_key(
                &banner,
                "2.4.11-nightly.1",
                TEST_MINISIGN_PUBKEY_B64,
            ),
            Some(receipt.binary_path)
        );
        let _ = fs::remove_dir_all(&root);
    }
}
