//! Build script for the native single-process Seaow Music desktop binary (`seaowmusic`).
//!
//! Embeds Windows PE version metadata (`ProductName = "Seaow Music"`, `FileDescription = "Seaow Music"`,
//! `CompanyName = "Seaow"`, `LegalCopyright = "Copyright © 2026 Seaow"`), a Per-Monitor V2 DPI-aware
//! application manifest so HiDPI Windows displays never bitmap-scale the GPU canvas, and the
//! channel-specific icon (Espresso Dark / Crema Light / Cold Brew Midnight) so Windows Task Manager
//! displays **"Seaow Music"** cleanly.

use std::path::Path;

fn windows_manifest_version() -> String {
    let raw = env!("CARGO_PKG_VERSION");
    let core = raw.split(['-', '+']).next().unwrap_or("2.5.0");
    let mut parts = core.split('.');
    let major = parts.next().and_then(|p| p.parse::<u16>().ok()).unwrap_or(2);
    let minor = parts.next().and_then(|p| p.parse::<u16>().ok()).unwrap_or(5);
    let patch = parts.next().and_then(|p| p.parse::<u16>().ok()).unwrap_or(0);
    format!("{major}.{minor}.{patch}.0")
}

fn channel_icon_path() -> &'static str {
    let channel = std::env::var("SEAOW_CHANNEL").unwrap_or_else(|_| "release".to_owned());
    let candidate = match channel.trim().to_ascii_lowercase().as_str() {
        "nightly" | "canary" => "../../flutter/assets/icons/channels/nightly/icon.ico",
        "beta" | "ptb" => "../../flutter/assets/icons/channels/beta/icon.ico",
        _ => "../../flutter/assets/icons/channels/release/icon.ico",
    };
    if Path::new(candidate).is_file() {
        candidate
    } else {
        "../shell/icons/icon.ico"
    }
}

fn build_windows_manifest(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="Seaow.Music" version="{version}" processorArchitecture="*"/>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#
    )
}

fn main() {
    let icon_path = channel_icon_path();
    println!("cargo:rerun-if-changed={icon_path}");
    println!("cargo:rerun-if-changed=../shell/icons/icon.ico");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");
    println!("cargo:rerun-if-env-changed=SEAOW_CHANNEL");
    println!("cargo:rerun-if-env-changed=SEAOW_DISCORD_APP_ID");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest = build_windows_manifest(&windows_manifest_version());
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon(icon_path);
        res.set_manifest(&manifest);
        res.set("ProductName", "Seaow Music");
        res.set("FileDescription", "Seaow Music");
        res.set("CompanyName", "Seaow");
        res.set("LegalCopyright", "Copyright \u{00a9} 2026 Seaow");
        res.set("OriginalFilename", "seaowmusic.exe");
        res.set("InternalName", "Seaow Music");
        res.compile()
            .expect("failed to compile Windows PE version resources for Seaow Music");
    }
}
