//! Build script for the native single-process Seaow Music desktop binary (`seaowmusic`).
//!
//! Embeds Windows PE version metadata (`ProductName = "Seaow Music"`, `FileDescription = "Seaow Music"`,
//! `CompanyName = "Seaow"`, `LegalCopyright = "Copyright © 2026 Seaow"`) and `../shell/icons/icon.ico`
//! so Windows Task Manager displays **"Seaow Music"** cleanly as a single native process.

fn main() {
    println!("cargo:rerun-if-changed=../shell/icons/icon.ico");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("../shell/icons/icon.ico");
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
