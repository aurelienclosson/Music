//! Pure cryptographic, SemVer, HTTPS host-pinning, confinement, and on-disk re-verification
//! primitives for the Seaow Desktop streaming updater.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::CoreError;
use crate::ffi::runtime_types::FfiCoreError;
use crate::library::fs_secure;

use super::storage::ReleaseChannel;

/// Official Seaow Desktop Minisign public key (key ID `481DFBE96ADEDA3F`).
pub const SEAOW_DESKTOP_MINISIGN_PUBKEY_B64: &str =
    "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDQ4MURGQkU5NkFERURBM0YKUldRLzJ0NXE2ZnNkU1BOYWFEVU8raGRMdDlHcXpBSjBvK0lCcURPUEozck95ZkVJbWtLY1p5NGQK";

/// Strictly pinned HTTPS hosts permitted to serve manifests and update binaries.
pub const ALLOWED_UPDATE_HOSTS: [&str; 2] = ["cdn.seaow.com", "music.seaow.com"];

/// Hard ceiling (512 MiB) on downloaded update payloads.
pub const MAX_UPDATE_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

#[cfg(target_os = "windows")]
pub const STAGED_UPDATE_FILENAME: &str = "SeaowMusic-Update.exe";
#[cfg(not(target_os = "windows"))]
pub const STAGED_UPDATE_FILENAME: &str = "seaow-music-update";

/// Structured updater verification, network, staging, and launch errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdaterError {
    EmptyBinaryPayload,
    PayloadTooLarge,
    InvalidPublicKey,
    InvalidSignatureEncoding,
    SignatureMismatch,
    InvalidVersion(String),
    DowngradeOrSameVersion { current: String, candidate: String },
    Sha256Mismatch { expected: String, actual: String },
    InvalidSha256Format,
    UnpinnedUpdateUrl(String),
    UnconfinedStagingPath(String),
    MissingPlatformArtifact(String),
    NotReady,
    Network(String),
    Io(String),
    SpawnFailed(String),
}

impl std::fmt::Display for UpdaterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyBinaryPayload => write!(f, "empty binary update payload"),
            Self::PayloadTooLarge => write!(f, "update payload exceeds size ceiling"),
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
            Self::UnconfinedStagingPath(p) => write!(f, "staging path escapes updates dir: {p}"),
            Self::MissingPlatformArtifact(p) => write!(f, "no manifest artifact for platform {p}"),
            Self::NotReady => write!(f, "no verified update is ready to install"),
            Self::Network(msg) => write!(f, "updater network failure: {msg}"),
            Self::Io(msg) => write!(f, "updater I/O failure: {msg}"),
            Self::SpawnFailed(msg) => write!(f, "failed to launch update installer: {msg}"),
        }
    }
}

impl std::error::Error for UpdaterError {}

impl UpdaterError {
    /// Returns zero-jargon localized consumer copy for `"en"` or `"fr"`.
    pub fn user_message(&self, lang: &str) -> String {
        let core = match self {
            Self::Network(_) => CoreError::Network(
                "Unable to check for updates. Check your internet connection.".into(),
            ),
            Self::NotReady => {
                CoreError::InvalidInput("No ready update is available to install.".into())
            }
            Self::Io(_) => CoreError::Storage("Unable to access saved files on this device.".into()),
            Self::SpawnFailed(_) => {
                CoreError::ServiceUnavailable("Unable to start the update installer.".into())
            }
            Self::EmptyBinaryPayload
            | Self::PayloadTooLarge
            | Self::InvalidPublicKey
            | Self::InvalidSignatureEncoding
            | Self::SignatureMismatch
            | Self::InvalidVersion(_)
            | Self::DowngradeOrSameVersion { .. }
            | Self::Sha256Mismatch { .. }
            | Self::InvalidSha256Format
            | Self::UnpinnedUpdateUrl(_)
            | Self::UnconfinedStagingPath(_)
            | Self::MissingPlatformArtifact(_) => CoreError::ServiceUnavailable(
                "Unable to verify the update. Please try again later.".into(),
            ),
        };
        core.user_message(lang)
    }

    /// Maps this updater error into a zero-jargon [`FfiCoreError`] for C-ABI envelopes.
    pub fn to_ffi_error(&self) -> FfiCoreError {
        match self {
            Self::Network(_) => FfiCoreError::Network {
                reason: "Unable to check for updates. Check your internet connection.".into(),
            },
            Self::NotReady => FfiCoreError::InvalidArgument {
                reason: "No ready update is available to install.".into(),
            },
            Self::Io(_) => FfiCoreError::Runtime {
                reason: "Unable to access saved files on this device.".into(),
            },
            Self::SpawnFailed(_) => FfiCoreError::Runtime {
                reason: "Unable to start the update installer.".into(),
            },
            _ => FfiCoreError::Runtime {
                reason: "Unable to verify the update. Please try again later.".into(),
            },
        }
    }
}

/// Per-platform signed binary entry inside `latest.json`.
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
#[derive(Debug, Clone)]
pub struct ParsedSemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Option<String>,
}

fn is_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_semver_part(part: Option<&str>, raw: &str) -> Result<u64, UpdaterError> {
    part.filter(|s| is_ascii_digits(s))
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| UpdaterError::InvalidVersion(raw.to_owned()))
}

fn cmp_prerelease_ident(a: &str, b: &str) -> std::cmp::Ordering {
    match (is_ascii_digits(a), is_ascii_digits(b)) {
        (true, true) => match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            _ => {
                let (ta, tb) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
                ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb))
            }
        },
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (false, false) => a.cmp(b),
    }
}

fn cmp_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut ia, mut ib) = (a.split('.'), b.split('.'));
    loop {
        match (ia.next(), ib.next()) {
            (Some(sa), Some(sb)) => match cmp_prerelease_ident(sa, sb) {
                std::cmp::Ordering::Equal => continue,
                non_eq => return non_eq,
            },
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
        }
    }
}

impl ParsedSemVer {
    pub fn parse(raw: &str) -> Result<Self, UpdaterError> {
        let raw_trimmed = raw.trim();
        let trimmed = raw_trimmed.strip_prefix('v').unwrap_or(raw_trimmed);
        if trimmed.is_empty() {
            return Err(UpdaterError::InvalidVersion(raw.to_owned()));
        }
        let without_build = match trimmed.split_once('+') {
            Some((core_pre, build)) if !build.is_empty() => core_pre,
            Some(_) => return Err(UpdaterError::InvalidVersion(raw.to_owned())),
            None => trimmed,
        };
        let (core, prerelease) = match without_build.split_once('-') {
            Some((c, pre))
                if !pre.is_empty()
                    && pre.split('.').all(|s| {
                        !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    }) =>
            {
                (c, Some(pre.to_owned()))
            }
            Some(_) => return Err(UpdaterError::InvalidVersion(raw.to_owned())),
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parse_semver_part(parts.next(), raw)?;
        let minor = parse_semver_part(parts.next(), raw)?;
        let patch = parse_semver_part(parts.next(), raw)?;
        if parts.next().is_some() {
            return Err(UpdaterError::InvalidVersion(raw.to_owned()));
        }
        Ok(Self { major, minor, patch, prerelease })
    }
}

impl PartialEq for ParsedSemVer {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}
impl Eq for ParsedSemVer {}

impl Ord for ParsedSemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(a), Some(b)) => cmp_prerelease(a, b),
            })
    }
}

impl PartialOrd for ParsedSemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Returns `true` strictly when `candidate` is newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> Result<bool, UpdaterError> {
    Ok(ParsedSemVer::parse(candidate)? > ParsedSemVer::parse(current)?)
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

/// Builds the canonical HTTPS manifest URL for `channel` (`release`, `ptb`, `canary`).
pub fn manifest_endpoint_url(channel: ReleaseChannel) -> String {
    format!(
        "https://cdn.seaow.com/updates/{}/latest.json",
        channel.slug()
    )
}

/// Pins update download URLs strictly to `https://{cdn,music}.seaow.com/updates/...`.
pub fn is_pinned_update_url(raw_url: &str) -> bool {
    if raw_url.chars().any(char::is_control) {
        return false;
    }
    let trimmed = raw_url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || !trimmed.starts_with("https://")
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        || trimmed.contains('\\')
        || trimmed.contains('%')
        || trimmed.contains("..")
    {
        return false;
    }
    let after = &trimmed["https://".len()..];
    let authority = after.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains(':') || authority.contains('@') {
        return false;
    }
    let raw_path = after.split(['?', '#']).next().unwrap_or("");
    if raw_path
        .split('/')
        .skip(1)
        .any(|seg| seg == "." || seg == "..")
    {
        return false;
    }
    let Ok(url) = url::Url::parse(trimmed) else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && !url.path().contains("..")
        && url.path().starts_with("/updates/")
        && url.host_str().is_some_and(|h| {
            ALLOWED_UPDATE_HOSTS
                .iter()
                .any(|allowed| h.eq_ignore_ascii_case(allowed))
        })
}

/// Test-only loopback URL allowlist override (never compiled into non-test builds).
#[cfg(test)]
pub(crate) fn is_allowed_update_url_for_base(raw_url: &str, test_base: Option<&str>) -> bool {
    if let Some(base) = test_base {
        let trimmed = raw_url.trim();
        if trimmed.starts_with(base) && !trimmed.contains("..") {
            if let Ok(parsed) = url::Url::parse(trimmed) {
                return matches!(parsed.host_str(), Some("127.0.0.1" | "localhost"));
            }
        }
        return false;
    }
    is_pinned_update_url(raw_url)
}

/// Computes lowercase 64-character hexadecimal SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    format_digest_hex(&digest)
}

fn format_digest_hex(digest: &[u8]) -> String {
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

/// Verifies `actual_hex` against `expected_hex` using 64-char hex validation and constant-time XOR fold.
pub fn verify_sha256_hex_constant_time(
    actual_hex: &str,
    expected_hex: &str,
) -> Result<String, UpdaterError> {
    let normalized = expected_hex.trim().to_ascii_lowercase();
    if normalized.len() != 64
        || !normalized
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(UpdaterError::InvalidSha256Format);
    }
    let actual = actual_hex.trim().to_ascii_lowercase();
    if actual.len() != 64 {
        return Err(UpdaterError::Sha256Mismatch {
            expected: normalized,
            actual,
        });
    }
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

/// Decodes a Minisign public key from raw text or base64-encoded Minisign pubkey format.
pub fn decode_minisign_pubkey(pubkey_input: &str) -> Result<PublicKey, UpdaterError> {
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

/// Decodes a Minisign detached signature from raw text or base64-encoded signature format.
pub fn decode_minisign_signature(sig_input: &str) -> Result<Signature, UpdaterError> {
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
    let ascii =
        std::str::from_utf8(&decoded).map_err(|_| UpdaterError::InvalidSignatureEncoding)?;
    Signature::decode(ascii.trim()).map_err(|_| UpdaterError::InvalidSignatureEncoding)
}

/// Verifies a staged binary file on disk in O(1) RAM via `PublicKey::verify_stream` + incremental
/// SHA-256 (falling back to bounded `PublicKey::verify` only on `UnsupportedLegacyMode`).
pub fn verify_file_signature_and_sha256(
    path: &Path,
    signature_text: &str,
    expected_sha256: Option<&str>,
    pubkey_text: &str,
) -> Result<String, UpdaterError> {
    let meta = fs::metadata(path).map_err(|e| UpdaterError::Io(e.to_string()))?;
    let len = meta.len();
    if len == 0 {
        return Err(UpdaterError::EmptyBinaryPayload);
    }
    if len > MAX_UPDATE_DOWNLOAD_BYTES {
        return Err(UpdaterError::PayloadTooLarge);
    }

    let key = decode_minisign_pubkey(pubkey_text)?;
    let signature = decode_minisign_signature(signature_text)?;

    let actual_sha = match key.verify_stream(&signature) {
        Ok(mut verifier) => {
            let file = File::open(path).map_err(|e| UpdaterError::Io(e.to_string()))?;
            let mut reader = BufReader::with_capacity(64 * 1024, file);
            let mut hasher = Sha256::new();
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| UpdaterError::Io(e.to_string()))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                verifier.update(&buf[..n]);
            }
            verifier
                .finalize()
                .map_err(|_| UpdaterError::SignatureMismatch)?;
            format_digest_hex(&hasher.finalize())
        }
        Err(minisign_verify::Error::UnsupportedLegacyMode) => {
            let bytes = fs::read(path).map_err(|e| UpdaterError::Io(e.to_string()))?;
            key.verify(&bytes, &signature, true)
                .map_err(|_| UpdaterError::SignatureMismatch)?;
            sha256_hex(&bytes)
        }
        Err(_) => return Err(UpdaterError::SignatureMismatch),
    };

    if let Some(expected) = expected_sha256 {
        verify_sha256_hex_constant_time(&actual_sha, expected)?;
    }
    Ok(actual_sha)
}

/// Validates and ensures `<local_dir>/updates` with `0700` private permissions.
pub fn validate_updates_dir(local_dir: &Path) -> Result<PathBuf, UpdaterError> {
    let raw = local_dir.to_string_lossy();
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err(UpdaterError::UnconfinedStagingPath(raw.into_owned()));
    }
    if local_dir
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(UpdaterError::UnconfinedStagingPath(raw.into_owned()));
    }
    let updates_dir = local_dir.join("updates");
    fs_secure::ensure_private_dir(&updates_dir).map_err(|e| UpdaterError::Io(e.to_string()))?;
    Ok(updates_dir)
}

/// Companion paths for a verified staged Desktop update inside `<local_dir>/updates`.
#[derive(Debug, Clone)]
pub struct StagedPaths {
    pub final_bin: PathBuf,
    pub sig_file: PathBuf,
    pub sha256_file: PathBuf,
    pub version_file: PathBuf,
}

/// Computes canonical staged artifact paths inside `updates_dir`.
pub fn staged_artifact_paths(updates_dir: &Path) -> StagedPaths {
    StagedPaths {
        final_bin: updates_dir.join(STAGED_UPDATE_FILENAME),
        sig_file: updates_dir.join(format!("{STAGED_UPDATE_FILENAME}.sig")),
        sha256_file: updates_dir.join(format!("{STAGED_UPDATE_FILENAME}.sha256")),
        version_file: updates_dir.join(format!("{STAGED_UPDATE_FILENAME}.version")),
    }
}

/// Removes all staged artifact files (used to immediately purge tampered/corrupt binaries).
pub fn purge_staged_files(paths: &StagedPaths) {
    let _ = fs::remove_file(&paths.final_bin);
    let _ = fs::remove_file(&paths.sig_file);
    let _ = fs::remove_file(&paths.sha256_file);
    let _ = fs::remove_file(&paths.version_file);
}

/// Receipt emitted after verifying an already-staged update artifact on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedStagedUpdate {
    pub version: String,
    pub binary_path: PathBuf,
    pub sha256: String,
}

/// Re-verifies the staged update on disk (SemVer > `current_version`, Minisign Ed25519, SHA-256).
///
/// Immediately purges tampered/corrupt staged files on verification failure.
pub fn verify_staged_on_disk(
    updates_dir: &Path,
    current_version: &str,
    pubkey_text: &str,
) -> Result<VerifiedStagedUpdate, UpdaterError> {
    let paths = staged_artifact_paths(updates_dir);
    if !paths.final_bin.is_file() || !paths.version_file.is_file() {
        return Err(UpdaterError::NotReady);
    }

    let cur_ver = ParsedSemVer::parse(current_version)?;

    let result = (|| -> Result<VerifiedStagedUpdate, UpdaterError> {
        let version = fs::read_to_string(&paths.version_file)
            .map_err(|_| UpdaterError::NotReady)?
            .trim()
            .to_owned();
        let staged_ver = ParsedSemVer::parse(&version)?;
        if staged_ver <= cur_ver {
            return Err(UpdaterError::NotReady);
        }
        let sig = fs::read_to_string(&paths.sig_file)
            .map_err(|_| UpdaterError::InvalidSignatureEncoding)?;
        let expected_sha = fs::read_to_string(&paths.sha256_file)
            .map_err(|_| UpdaterError::InvalidSha256Format)?;
        let sha256 = verify_file_signature_and_sha256(
            &paths.final_bin,
            &sig,
            Some(expected_sha.trim()),
            pubkey_text,
        )?;
        Ok(VerifiedStagedUpdate {
            version,
            binary_path: paths.final_bin.clone(),
            sha256,
        })
    })();

    if result.is_err() {
        purge_staged_files(&paths);
    }
    result
}

/// Validates a parsed manifest against `current_version`, `platform_key`, URL pin, and signature format.
pub fn evaluate_manifest_for_platform(
    manifest: &DesktopUpdateManifest,
    current_version: &str,
    platform_key: &str,
    #[cfg(test)] test_base: Option<&str>,
) -> Result<Option<PlatformArtifactEntry>, UpdaterError> {
    if !is_newer_version(current_version, &manifest.version)? {
        return Ok(None);
    }
    let entry = manifest
        .platforms
        .get(platform_key)
        .ok_or_else(|| UpdaterError::MissingPlatformArtifact(platform_key.to_owned()))?;
    #[cfg(test)]
    let url_ok = is_allowed_update_url_for_base(&entry.url, test_base);
    #[cfg(not(test))]
    let url_ok = is_pinned_update_url(&entry.url);
    if !url_ok {
        return Err(UpdaterError::UnpinnedUpdateUrl(entry.url.clone()));
    }
    decode_minisign_signature(&entry.signature)?;
    Ok(Some(entry.clone()))
}

/// RAII guard removing a temporary `.part` download file if verification or swap fails.
pub(crate) struct TempPartGuard {
    path: PathBuf,
    armed: bool,
}

impl TempPartGuard {
    pub fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempPartGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Creates a unique private (`0600`) `.part` file inside `updates_dir` for streaming download.
pub(crate) fn create_unique_part_file(
    updates_dir: &Path,
) -> Result<(PathBuf, std::fs::File), UpdaterError> {
    let mut suffix = [0u8; 8];
    let _ = getrandom::fill(&mut suffix);
    let hex: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
    let part_path = updates_dir.join(format!("{STAGED_UPDATE_FILENAME}.{hex}.part"));
    let file = fs_secure::create_private_new(&part_path)
        .map_err(|e| UpdaterError::Io(e.to_string()))?;
    Ok((part_path, file))
}

/// Marks a verified staged binary executable (`0700`) on Unix systems.
pub(crate) fn set_executable_mode(path: &Path) -> Result<(), UpdaterError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|e| UpdaterError::Io(e.to_string()))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Atomically swaps a verified `.part` binary over `final_bin`, rotating locked Windows backups.
pub(crate) fn atomic_swap_staged_binary(
    updates_dir: &Path,
    part_path: &Path,
    final_bin: &Path,
) -> Result<(), UpdaterError> {
    set_executable_mode(part_path)?;
    if final_bin.exists() {
        let backup_old = updates_dir.join(format!("{STAGED_UPDATE_FILENAME}.old"));
        let _ = fs::remove_file(&backup_old);
        if fs::rename(final_bin, &backup_old).is_err() {
            let unique = updates_dir.join(format!(
                "{STAGED_UPDATE_FILENAME}.old.{}",
                std::process::id()
            ));
            let _ = fs::rename(final_bin, unique);
        }
    }
    fs::rename(part_path, final_bin).map_err(|e| UpdaterError::Io(e.to_string()))
}
