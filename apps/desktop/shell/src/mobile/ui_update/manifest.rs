//! Authenticate an entire Android UI release before interpreting its contents.
//! Trust anchors come from the APK, never from a downloaded manifest.

use std::collections::BTreeSet;

use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub type UiResult<T> = Result<T, String>;
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;
pub const MAX_ENVELOPE_BYTES: usize = 384 * 1024;
pub const MAX_FILES: usize = 256;
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct NativePolicy<'a> {
    pub package: &'a str,
    pub channel: &'a str,
    pub native_api: u32,
    pub native_version_code: u64,
    pub capabilities: &'a [&'a str],
    pub asset_origin: &'a str,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ManifestFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub package: String,
    pub channel: String,
    pub release_id: String,
    pub sequence: u64,
    pub ui_version: String,
    pub native_api: u32,
    pub min_native_version_code: u64,
    pub max_native_version_code: u64,
    pub required_capabilities: Vec<String>,
    pub asset_origin: String,
    pub entry: String,
    pub files: Vec<ManifestFile>,
    pub total_size: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Envelope {
    manifest_base64: String,
    signature: String,
}

/// Fields remain private: unsigned deserialization cannot construct this type.
#[derive(Clone, Debug)]
pub struct VerifiedManifest {
    manifest: Manifest,
    #[allow(dead_code)]
    envelope: Vec<u8>,
    digest: String,
}

impl VerifiedManifest {
    /// Accept an ASCII Minisign public-key file, its Tauri-style Base64 wrapping,
    /// or the 56-character public-key record. No path or private key is accepted.
    pub fn from_envelope(
        bytes: &[u8],
        trusted_key: &str,
        policy: &NativePolicy<'_>,
    ) -> UiResult<Self> {
        if bytes.is_empty() || bytes.len() > MAX_ENVELOPE_BYTES {
            return Err("ui_manifest_size".into());
        }
        let envelope: Envelope =
            serde_json::from_slice(bytes).map_err(|_| "ui_manifest_envelope")?;
        if envelope.manifest_base64.len() > MAX_MANIFEST_BYTES.div_ceil(3) * 4
            || envelope.signature.is_empty()
            || envelope.signature.len() > 8192
        {
            return Err("ui_manifest_size".into());
        }
        let payload = STANDARD
            .decode(&envelope.manifest_base64)
            .map_err(|_| "ui_manifest_encoding")?;
        if payload.is_empty() || payload.len() > MAX_MANIFEST_BYTES {
            return Err("ui_manifest_size".into());
        }
        let key = decode_public_key(trusted_key)?;
        let signature = decode_signature(&envelope.signature)?;
        // Modern Minisign prehash only. This also authenticates the trusted comment.
        key.verify(&payload, &signature, false)
            .map_err(|_| "ui_manifest_signature")?;
        let manifest: Manifest =
            serde_json::from_slice(&payload).map_err(|_| "ui_manifest_payload")?;
        manifest.validate(policy)?;
        Ok(Self {
            manifest,
            envelope: bytes.to_vec(),
            digest: sha256_hex(&payload),
        })
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    #[allow(dead_code)]
    pub fn envelope_bytes(&self) -> &[u8] {
        &self.envelope
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
}

fn decode_public_key(input: &str) -> UiResult<PublicKey> {
    if input.len() > 4096 {
        return Err("ui_trust_key".into());
    }
    let input = input.trim();
    if input.starts_with("untrusted comment: ") {
        return PublicKey::decode(input).map_err(|_| "ui_trust_key".into());
    }
    if let Ok(key) = PublicKey::from_base64(input) {
        return Ok(key);
    }
    let decoded = STANDARD.decode(input).map_err(|_| "ui_trust_key")?;
    let ascii = std::str::from_utf8(&decoded).map_err(|_| "ui_trust_key")?;
    if !ascii.starts_with("untrusted comment: ") {
        return Err("ui_trust_key".into());
    }
    PublicKey::decode(ascii.trim()).map_err(|_| "ui_trust_key".into())
}

fn decode_signature(input: &str) -> UiResult<Signature> {
    let input = input.trim();
    if input.starts_with("untrusted comment: ") {
        return Signature::decode(input).map_err(|_| "ui_manifest_signature".into());
    }
    let decoded = STANDARD
        .decode(input)
        .map_err(|_| "ui_manifest_signature")?;
    let ascii = std::str::from_utf8(&decoded).map_err(|_| "ui_manifest_signature")?;
    if !ascii.starts_with("untrusted comment: ") {
        return Err("ui_manifest_signature".into());
    }
    Signature::decode(ascii.trim()).map_err(|_| "ui_manifest_signature".into())
}

impl Manifest {
    fn validate(&self, policy: &NativePolicy<'_>) -> UiResult<()> {
        if self.schema != 1 || self.package != policy.package || self.channel != policy.channel {
            return Err("ui_manifest_scope".into());
        }
        if !valid_release_id(&self.release_id) || self.sequence == 0 || self.ui_version.len() > 64 {
            return Err("ui_manifest_identity".into());
        }
        let parsed_ui_version = semver::Version::parse(&self.ui_version)
            .map_err(|_| "ui_manifest_identity".to_owned())?;
        if self.native_api != policy.native_api
            || self.min_native_version_code > self.max_native_version_code
            || policy.native_version_code < self.min_native_version_code
            || policy.native_version_code > self.max_native_version_code
        {
            return Err("ui_native_incompatible".into());
        }
        let native_base = (
            policy.native_version_code / 1_000_000,
            (policy.native_version_code / 1_000) % 1_000,
            policy.native_version_code % 1_000,
        );
        let ui_base = (
            parsed_ui_version.major,
            parsed_ui_version.minor,
            parsed_ui_version.patch,
        );
        if ui_base < native_base {
            return Err("ui_release_older_than_native".into());
        }
        if self.asset_origin != policy.asset_origin
            || !matches!(
                self.asset_origin.as_str(),
                "http://tauri.localhost" | "https://tauri.localhost"
            )
        {
            return Err("ui_asset_origin".into());
        }
        let mut capabilities = BTreeSet::new();
        if self.required_capabilities.len() > 32
            || self.required_capabilities.iter().any(|capability| {
                !valid_capability(capability)
                    || !capabilities.insert(capability)
                    || !policy.capabilities.contains(&capability.as_str())
            })
        {
            return Err("ui_native_incompatible".into());
        }
        if self.entry != "index.html"
            || self.files.is_empty()
            || self.files.len() > MAX_FILES
            || self.total_size == 0
            || self.total_size > MAX_TOTAL_BYTES
        {
            return Err("ui_manifest_files".into());
        }
        let mut paths = BTreeSet::new();
        let mut total = 0u64;
        let mut has_entry = false;
        for file in &self.files {
            if !valid_asset_path(&file.path)
                || file.size > MAX_FILE_BYTES
                || !valid_digest(&file.sha256)
                || !paths.insert(file.path.to_ascii_lowercase())
            {
                return Err("ui_manifest_files".into());
            }
            total = total.checked_add(file.size).ok_or("ui_manifest_files")?;
            if total > MAX_TOTAL_BYTES {
                return Err("ui_manifest_files".into());
            }
            if file.path == self.entry {
                has_entry = file.size > 0;
            }
        }
        if !has_entry || total != self.total_size {
            return Err("ui_manifest_files".into());
        }
        Ok(())
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut result = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(result, "{byte:02x}");
    }
    result
}

pub fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_release_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn valid_capability(capability: &str) -> bool {
    !capability.is_empty()
        && capability.len() <= 64
        && capability.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

/// Reject URL encodings, Windows aliases/devices and every traversal spelling.
pub fn valid_asset_path(path: &str) -> bool {
    if path.is_empty() || path.len() > 240 || !path.is_ascii() {
        return false;
    }
    for part in path.split('/') {
        if part.is_empty()
            || part.len() > 100
            || part == "."
            || part == ".."
            || part.ends_with('.')
            || !part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        {
            return false;
        }
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || stem
                .strip_prefix("COM")
                .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
            || stem
                .strip_prefix("LPT")
                .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
        {
            return false;
        }
    }
    let extension = path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        extension.as_str(),
        "html"
            | "js"
            | "mjs"
            | "css"
            | "json"
            | "svg"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "gif"
            | "ico"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "txt"
            | "avif"
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn policy() -> NativePolicy<'static> {
        NativePolicy {
            package: "com.seaow.music",
            channel: "android-ui-stable",
            native_api: 1,
            native_version_code: 1000000,
            capabilities: &["seaow-ui-v1"],
            asset_origin: "http://tauri.localhost",
        }
    }

    pub(super) fn unsigned() -> Manifest {
        Manifest {
            schema: 1,
            package: policy().package.into(),
            channel: policy().channel.into(),
            release_id: "test-release".into(),
            sequence: 1,
            ui_version: "1.0.1".into(),
            native_api: 1,
            min_native_version_code: 1000000,
            max_native_version_code: 1000000,
            required_capabilities: vec!["seaow-ui-v1".into()],
            asset_origin: policy().asset_origin.into(),
            entry: "index.html".into(),
            files: vec![ManifestFile {
                path: "index.html".into(),
                size: 4,
                sha256: sha256_hex(b"test"),
            }],
            total_size: 4,
        }
    }

    #[test]
    fn rejects_paths_and_windows_aliases_before_filesystem_access() {
        for path in [
            "../secret.js",
            "/index.html",
            "a//index.html",
            "a/./app.js",
            "a/../app.js",
            "a\\app.js",
            "C:/app.js",
            "app.js:stream",
            "a%2fb.js",
            "app.js?x=1",
            "app.js#x",
            "NUL.js",
            "a/CON/index.html",
            "COM1.txt",
            "LPT9.js",
            "a./app.js",
            "é.js",
            "app.js\0",
            "evil.apk",
            "evil.dex",
            "evil.jar",
            "evil.so",
            "evil.wasm",
        ] {
            assert!(!valid_asset_path(path), "{path}");
        }
        for path in [
            "index.html",
            "_app/immutable/entry/start.A-b_1.js",
            "fonts/font.woff2",
            "img/a.b.svg",
        ] {
            assert!(valid_asset_path(path), "{path}");
        }
    }

    #[test]
    fn validates_scope_native_contract_origin_and_capabilities() {
        let valid = unsigned();
        assert!(valid.validate(&policy()).is_ok());
        for field in [
            "schema", "package", "channel", "api", "min", "max", "caps", "origin", "sequence",
            "version",
        ] {
            let mut changed = valid.clone();
            match field {
                "schema" => changed.schema = 2,
                "package" => changed.package = "other".into(),
                "channel" => changed.channel = "other".into(),
                "api" => changed.native_api = 2,
                "min" => changed.min_native_version_code += 1,
                "max" => changed.max_native_version_code -= 1,
                "caps" => changed.required_capabilities.push("unknown".into()),
                "origin" => changed.asset_origin = "https://evil.test".into(),
                "sequence" => changed.sequence = 0,
                _ => changed.ui_version = "not-a-version".into(),
            }
            assert!(changed.validate(&policy()).is_err(), "{field}");
        }
    }

    #[test]
    fn rejects_duplicate_case_aliases_sizes_hashes_and_missing_entry() {
        let valid = unsigned();
        for field in [
            "duplicate",
            "case",
            "sum",
            "size",
            "hash",
            "entry",
            "empty",
            "count",
        ] {
            let mut changed = valid.clone();
            match field {
                "duplicate" => changed.files.push(changed.files[0].clone()),
                "case" => {
                    let mut file = changed.files[0].clone();
                    file.path = "INDEX.html".into();
                    changed.files.push(file);
                }
                "sum" => changed.total_size += 1,
                "size" => changed.files[0].size = MAX_FILE_BYTES + 1,
                "hash" => changed.files[0].sha256 = "A".repeat(64),
                "entry" => changed.entry = "other.html".into(),
                "count" => changed.files = vec![changed.files[0].clone(); MAX_FILES + 1],
                _ => changed.files.clear(),
            }
            assert!(changed.validate(&policy()).is_err(), "{field}");
        }
    }

    #[test]
    fn rejects_stale_ui_version_older_than_installed_native_apk() {
        let mut p = policy();
        p.native_version_code = 1_000_004; // 1.0.4
        let mut stale = unsigned();
        stale.min_native_version_code = 1_000_000;
        stale.max_native_version_code = 1_999_999;
        stale.ui_version = "1.0.3-r2".into();
        assert_eq!(stale.validate(&p).unwrap_err(), "ui_release_older_than_native");

        let mut matching_pre = stale.clone();
        matching_pre.ui_version = "1.0.4-r1".into();
        assert!(matching_pre.validate(&p).is_ok());

        let mut newer = stale;
        newer.ui_version = "1.0.5-r1".into();
        assert!(newer.validate(&p).is_ok());
    }

    #[test]
    fn signature_authentication_precedes_payload_parsing() {
        let bytes = serde_json::to_vec(
            &serde_json::json!({"manifestBase64": STANDARD.encode(b"not JSON"),
            "signature": "invalid"}),
        )
        .unwrap();
        assert_eq!(
            VerifiedManifest::from_envelope(&bytes, FIXTURE_KEY, &policy()).unwrap_err(),
            "ui_manifest_signature"
        );
        assert_eq!(
            VerifiedManifest::from_envelope(
                &vec![0; MAX_ENVELOPE_BYTES + 1],
                FIXTURE_KEY,
                &policy()
            )
            .unwrap_err(),
            "ui_manifest_size"
        );
    }

    pub(crate) const FIXTURE_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDUzNDU0MTRGMDAwMTAwMDAKUldSVFJVRlBBQUVBQUsvZ1h1cXBMZ0x6WjYyTEtoQ3pPZ3VTOUc5VDJJaTNJQkJNcmFJd2RNSjMK";
    const ENVELOPE_1: &str = "{\"manifestBase64\":\"eyJzY2hlbWEiOjEsInBhY2thZ2UiOiJjb20uc2Vhb3cubXVzaWMiLCJjaGFubmVsIjoiYW5kcm9pZC11aS1zdGFibGUiLCJyZWxlYXNlSWQiOiJ0ZXN0LXJlbGVhc2UtMSIsInNlcXVlbmNlIjoxLCJ1aVZlcnNpb24iOiIxLjAuMSIsIm5hdGl2ZUFwaSI6MSwibWluTmF0aXZlVmVyc2lvbkNvZGUiOjEwMDAwMDAsIm1heE5hdGl2ZVZlcnNpb25Db2RlIjoxMDAwMDAwLCJyZXF1aXJlZENhcGFiaWxpdGllcyI6WyJzZWFvdy11aS12MSJdLCJhc3NldE9yaWdpbiI6Imh0dHA6Ly90YXVyaS5sb2NhbGhvc3QiLCJlbnRyeSI6ImluZGV4Lmh0bWwiLCJmaWxlcyI6W3sicGF0aCI6ImluZGV4Lmh0bWwiLCJzaXplIjo0LCJzaGEyNTYiOiI5Zjg2ZDA4MTg4NGM3ZDY1OWEyZmVhYTBjNTVhZDAxNWEzYmY0ZjFiMmIwYjgyMmNkMTVkNmMxNWIwZjAwYTA4In0seyJwYXRoIjoiX2FwcC9hcHAuanMiLCJzaXplIjo3LCJzaGEyNTYiOiI0ZjU2MDQ1YzI5NTYxN2QwOTQ4NDNkYWY0NmEwYjY2NjQ3MmQ1NjEzZDIzMmI5ZmUzMDIyMjQyNDhlZDRkMzYyIn1dLCJ0b3RhbFNpemUiOjExfQ==\",\"signature\":\"dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHNlYW93IHRlc3Qga2V5ClJVUlRSVUZQQUFFQUFMOHhBZklub3RNN2pkcnB4ajF0S0ovWndMZTdUQUl6ay9mb0Eva1cxWG1kb2RSUm82QVBxWlRRaHAwaHlzMnIrNmR0THJNQ1kyWG1yMitoNStqSDFRcz0KdHJ1c3RlZCBjb21tZW50OiB0aW1lc3RhbXA6MTc5MzA0MzUzMAlmaWxlOm1hbmlmZXN0LTEuanNvbgpRSTJ3NVpOSHZOOTZKS1c0WlBOWFBTK2JyWmREZmgyZ2ZjNW9jOWo2cDM0K0N0OWI1OWJWRTJtbzNqM3NMaXVlVHlvdklCOXBnMzRleEduczRwV1FDdz09Cg==\"}";
    const ENVELOPE_2: &str = "{\"manifestBase64\":\"eyJzY2hlbWEiOjEsInBhY2thZ2UiOiJjb20uc2Vhb3cubXVzaWMiLCJjaGFubmVsIjoiYW5kcm9pZC11aS1zdGFibGUiLCJyZWxlYXNlSWQiOiJ0ZXN0LXJlbGVhc2UtMiIsInNlcXVlbmNlIjoyLCJ1aVZlcnNpb24iOiIxLjAuMiIsIm5hdGl2ZUFwaSI6MSwibWluTmF0aXZlVmVyc2lvbkNvZGUiOjEwMDAwMDAsIm1heE5hdGl2ZVZlcnNpb25Db2RlIjoxMDAwMDAwLCJyZXF1aXJlZENhcGFiaWxpdGllcyI6WyJzZWFvdy11aS12MSJdLCJhc3NldE9yaWdpbiI6Imh0dHA6Ly90YXVyaS5sb2NhbGhvc3QiLCJlbnRyeSI6ImluZGV4Lmh0bWwiLCJmaWxlcyI6W3sicGF0aCI6ImluZGV4Lmh0bWwiLCJzaXplIjo0LCJzaGEyNTYiOiI5Zjg2ZDA4MTg4NGM3ZDY1OWEyZmVhYTBjNTVhZDAxNWEzYmY0ZjFiMmIwYjgyMmNkMTVkNmMxNWIwZjAwYTA4In0seyJwYXRoIjoiX2FwcC9hcHAuanMiLCJzaXplIjo3LCJzaGEyNTYiOiI0ZjU2MDQ1YzI5NTYxN2QwOTQ4NDNkYWY0NmEwYjY2NjQ3MmQ1NjEzZDIzMmI5ZmUzMDIyMjQyNDhlZDRkMzYyIn1dLCJ0b3RhbFNpemUiOjExfQ==\",\"signature\":\"dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHNlYW93IHRlc3Qga2V5ClJVUlRSVUZQQUFFQUFGYVVkUWtlbk1pWjdpNXI5dlJmVEg1Z0prR2hORE1kNEZRSHE3SnVrL291Wjh3dHFUdUQzM0xadVJZM2NLWU5DMXFDY2l4aEwvTEpQeGtOZ282VktBdz0KdHJ1c3RlZCBjb21tZW50OiB0aW1lc3RhbXA6MTc5MzA0MzUzMAlmaWxlOm1hbmlmZXN0LTIuanNvbgo2WjZLd1BlYXlneE9BUVZuSjE5ODgzZTNUM1R3cWJCV1hCTnhqQ2lLenhFSGFmU0grKzE5Q09SY0M2UzRZdFFBZGhNYVhXVnI3V1pKdVAvcjQ5WFJEZz09Cg==\"}";
    const ENVELOPE_3: &str = "{\"manifestBase64\":\"eyJzY2hlbWEiOjEsInBhY2thZ2UiOiJjb20uc2Vhb3cubXVzaWMiLCJjaGFubmVsIjoiYW5kcm9pZC11aS1zdGFibGUiLCJyZWxlYXNlSWQiOiJ0ZXN0LXJlbGVhc2UtMyIsInNlcXVlbmNlIjozLCJ1aVZlcnNpb24iOiIxLjAuMyIsIm5hdGl2ZUFwaSI6MSwibWluTmF0aXZlVmVyc2lvbkNvZGUiOjEwMDAwMDAsIm1heE5hdGl2ZVZlcnNpb25Db2RlIjoxMDAwMDAwLCJyZXF1aXJlZENhcGFiaWxpdGllcyI6WyJzZWFvdy11aS12MSJdLCJhc3NldE9yaWdpbiI6Imh0dHA6Ly90YXVyaS5sb2NhbGhvc3QiLCJlbnRyeSI6ImluZGV4Lmh0bWwiLCJmaWxlcyI6W3sicGF0aCI6ImluZGV4Lmh0bWwiLCJzaXplIjo0LCJzaGEyNTYiOiI5Zjg2ZDA4MTg4NGM3ZDY1OWEyZmVhYTBjNTVhZDAxNWEzYmY0ZjFiMmIwYjgyMmNkMTVkNmMxNWIwZjAwYTA4In0seyJwYXRoIjoiX2FwcC9hcHAuanMiLCJzaXplIjo3LCJzaGEyNTYiOiI0ZjU2MDQ1YzI5NTYxN2QwOTQ4NDNkYWY0NmEwYjY2NjQ3MmQ1NjEzZDIzMmI5ZmUzMDIyMjQyNDhlZDRkMzYyIn1dLCJ0b3RhbFNpemUiOjExfQ==\",\"signature\":\"dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHNlYW93IHRlc3Qga2V5ClJVUlRSVUZQQUFFQUFKTm40QXE3RmFhS3ZxVjBNQ0U1UHNzSjBEaXFncmZCR05keDd4MnJiTEZhU0ZwdFY0MklJM3ZNMTZDc1l3Wk9mUTBkWFIrVGswblNIMDlwcFJGMml3WT0KdHJ1c3RlZCBjb21tZW50OiB0aW1lc3RhbXA6MTc5MzA0MzUzMAlmaWxlOm1hbmlmZXN0LTMuanNvbgordERNRitZaE96UXorWWlXUjBtYVpzMk50UWY1VWY0cWYvbFZkSmliU2RnN3V2OG4vcHJrVi9kdTNtVGlwcGFkZDZ2NE0vU3A5dkcyYS80ZHRBRGNEdz09Cg==\"}";
    pub(crate) fn verified(sequence: u64) -> VerifiedManifest {
        let envelope = match sequence {
            1 => ENVELOPE_1,
            2 => ENVELOPE_2,
            3 => ENVELOPE_3,
            _ => panic!("unknown fixture"),
        };
        VerifiedManifest::from_envelope(envelope.as_bytes(), FIXTURE_KEY, &policy()).unwrap()
    }

    #[test]
    fn authenticates_real_cli_signatures_and_all_supported_public_key_forms() {
        for sequence in 1..=3 {
            assert_eq!(verified(sequence).manifest().sequence, sequence);
        }
        let ascii = String::from_utf8(STANDARD.decode(FIXTURE_KEY).unwrap()).unwrap();
        let record = ascii.lines().nth(1).unwrap();
        assert!(VerifiedManifest::from_envelope(ENVELOPE_1.as_bytes(), &ascii, &policy()).is_ok());
        assert!(VerifiedManifest::from_envelope(ENVELOPE_1.as_bytes(), record, &policy()).is_ok());
        let mut envelope: serde_json::Value = serde_json::from_str(ENVELOPE_1).unwrap();
        envelope["signature"] = String::from_utf8(
            STANDARD
                .decode(envelope["signature"].as_str().unwrap())
                .unwrap(),
        )
        .unwrap()
        .into();
        assert!(VerifiedManifest::from_envelope(
            &serde_json::to_vec(&envelope).unwrap(),
            FIXTURE_KEY,
            &policy()
        )
        .is_ok());
    }

    #[test]
    fn rejects_tampered_payload_signature_and_mismatching_native_policy() {
        let mut envelope: serde_json::Value = serde_json::from_str(ENVELOPE_1).unwrap();
        let mut payload = STANDARD
            .decode(envelope["manifestBase64"].as_str().unwrap())
            .unwrap();
        payload[0] ^= 1;
        envelope["manifestBase64"] = STANDARD.encode(payload).into();
        assert_eq!(
            VerifiedManifest::from_envelope(
                &serde_json::to_vec(&envelope).unwrap(),
                FIXTURE_KEY,
                &policy()
            )
            .unwrap_err(),
            "ui_manifest_signature"
        );
        let mut wrong_policy = policy();
        wrong_policy.native_api += 1;
        assert_eq!(
            VerifiedManifest::from_envelope(ENVELOPE_1.as_bytes(), FIXTURE_KEY, &wrong_policy)
                .unwrap_err(),
            "ui_native_incompatible"
        );
        let mut envelope: serde_json::Value = serde_json::from_str(ENVELOPE_1).unwrap();
        let signature = envelope["signature"].as_str().unwrap();
        envelope["signature"] = format!("{}x{}", &signature[..20], &signature[21..]).into();
        assert!(VerifiedManifest::from_envelope(
            &serde_json::to_vec(&envelope).unwrap(),
            FIXTURE_KEY,
            &policy()
        )
        .is_err());
    }
}
