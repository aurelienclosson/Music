//! Offline release verifier used by the Android UI publisher. No application,
//! WebView, network request or deployment is started by this command.
#[path = "../src/mobile/ui_update/manifest.rs"]
mod manifest;

use std::{fs::File, io::Read};
use manifest::{NativePolicy, VerifiedManifest, MAX_ENVELOPE_BYTES, sha256_hex};

fn bounded_file(path: &str, limit: usize) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    File::open(path).map_err(|_| "ui_verifier_read")?.take((limit + 1) as u64)
        .read_to_end(&mut bytes).map_err(|_| "ui_verifier_read")?;
    if bytes.is_empty() || bytes.len() > limit { return Err("ui_verifier_size"); }
    Ok(bytes)
}

fn verify() -> Result<serde_json::Value, String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.len() != 3 { return Err("ui_verifier_arguments".into()); }
    let code: u64 = arguments[2].parse().map_err(|_| "ui_verifier_native_code")?;
    if code == 0 { return Err("ui_verifier_native_code".into()); }
    let envelope = bounded_file(&arguments[0], MAX_ENVELOPE_BYTES)?;
    let key = bounded_file(&arguments[1], 4096)?;
    let key = std::str::from_utf8(&key).map_err(|_| "ui_verifier_key")?;
    let policy = NativePolicy { package: "com.seaow.music", channel: "android-ui-stable", native_api: 1,
        native_version_code: code, capabilities: &["seaow-ui-v1"], asset_origin: "http://tauri.localhost" };
    let verified = VerifiedManifest::from_envelope(&envelope, key, &policy)?;
    Ok(serde_json::json!({ "verified": true, "envelopeSha256": sha256_hex(&envelope),
        "manifestSha256": verified.digest(), "releaseId": verified.manifest().release_id,
        "sequence": verified.manifest().sequence }))
}

fn main() {
    match verify() {
        Ok(result) => println!("{result}"),
        Err(code) => { eprintln!("{code}"); std::process::exit(1); }
    }
}
