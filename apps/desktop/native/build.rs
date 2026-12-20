//! Build script for the native single-process Seaow Music desktop binary (`seaowmusic`).
//!
//! Embeds Windows PE version metadata (`ProductName = "Seaow Music"`, `FileDescription = "Seaow Music"`,
//! `CompanyName = "Seaow"`, `LegalCopyright = "Copyright © 2026 Seaow"`), a Per-Monitor V2 DPI-aware
//! application manifest so HiDPI Windows displays never bitmap-scale the GPU canvas, and
//! `../shell/icons/icon.ico` so Windows Task Manager displays **"Seaow Music"** cleanly.

const WINDOWS_APP_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="Seaow.Music" version="2.2.1.0" processorArchitecture="*"/>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=../shell/icons/icon.ico");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("../shell/icons/icon.ico");
        res.set_manifest(WINDOWS_APP_MANIFEST);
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
