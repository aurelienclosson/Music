fn main() {
    println!("cargo:rerun-if-env-changed=SEAOW_DISCORD_APP_ID");
    println!("cargo:rerun-if-env-changed=SEAOW_DISCORD_CLIENT_ID");

    let is_windows_msvc_dev = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var("PROFILE").as_deref() != Ok("release");

    if is_windows_msvc_dev {
        // In debug/test builds on Windows MSVC, tauri-build links `resource.lib` only into `[[bin]]`
        // targets (`rustc-link-arg-bins`), leaving `[lib]` unit-test binaries without a ComCtl32 v6
        // manifest (`0xc0000139 STATUS_ENTRYPOINT_NOT_FOUND`), while passing `resource.lib` via
        // `rustc-link-arg` duplicates VERSION resources on `[[bin]]` targets (`CVT1100`).
        // Omit RT_MANIFEST from `resource.lib` in dev/test and let `link.exe` embed ComCtl32 v6
        // once across all targets; release builds continue using `tauri_build::build()` unchanged.
        let attrs = tauri_build::Attributes::new()
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
        tauri_build::try_build(attrs).expect("failed to run tauri-build");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    } else {
        tauri_build::build();
    }
}
