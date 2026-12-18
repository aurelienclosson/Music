//! Standalone native verifier for signed Seaow Music Android OTA UI manifests.
//! Uses the exact `VerifiedManifest::from_envelope` trust verification logic compiled into the APK.
//!
//! Usage:
//!   manifest_verifier <latest.json> <ui_update_public_key.txt> <native_version_code>

use std::{env, fs, process};

use seaow_music_lib::mobile::ui_update::manifest::{sha256_hex, NativePolicy, VerifiedManifest};
use serde_json::json;

const CAPABILITIES: &[&str] = &["seaow-ui-v1", "seaow-innertube-v1", "seaow-ext-settings-v1"];

fn run() -> Result<String, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("usage: manifest_verifier <envelope_path> <public_key_path> <native_version_code>".into());
    }
    let envelope_bytes = fs::read(&args[0]).map_err(|e| format!("failed to read envelope: {e}"))?;
    let public_key = fs::read_to_string(&args[1]).map_err(|e| format!("failed to read public key: {e}"))?;
    let native_version_code: u64 = args[2]
        .parse()
        .map_err(|_| "invalid native_version_code".to_owned())?;

    let policy = NativePolicy {
        package: "com.seaow.music",
        channel: "android-ui-stable",
        native_api: 1,
        native_version_code,
        capabilities: CAPABILITIES,
        asset_origin: "http://tauri.localhost",
    };

    let verified = VerifiedManifest::from_envelope(&envelope_bytes, &public_key, &policy)?;
    let manifest = verified.manifest();
    let receipt = json!({
        "verified": true,
        "envelopeSha256": sha256_hex(&envelope_bytes),
        "manifestSha256": verified.digest(),
        "releaseId": manifest.release_id,
        "sequence": manifest.sequence,
        "uiVersion": manifest.ui_version,
        "fileCount": manifest.files.len(),
        "totalSize": manifest.total_size
    });
    serde_json::to_string(&receipt).map_err(|e| format!("failed to serialize receipt: {e}"))
}

fn main() {
    match run() {
        Ok(json) => println!("{json}"),
        Err(err) => {
            eprintln!("manifest_verifier: {err}");
            process::exit(1);
        }
    }
}
