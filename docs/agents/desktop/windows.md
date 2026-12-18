# WindowsAgent — Windows Platform & NSIS Installer

## Responsibilities

- **Native Windows 10/11 Integration (`core/` & `apps/desktop/shell/src/`)**:
  - `core/src/library/paths.rs` & `apps/desktop/shell/src/shared/paths.rs`: Unified **`Seaow/Music`** directory hierarchy: `%APPDATA%\Seaow\Music` (config) and `%LOCALAPPDATA%\Seaow\Music` (local data, offline `.seao`, logs, cache, isolated WebView2 profile `EBWebView`, and Shadow Updater `bin\seaow-music.exe`), plus isolated `Seaow\Music PTB` and `Seaow\Music Canary` channel directories.
  - `apps/desktop/shell/src/shared/media.rs`: System Media Transport Controls (SMTC via `souvlaki`), `SetPosition`/`Stop`, `AppUserModelId` (`com.seaow.music`) registration, and Start Menu shortcut handling.
  - `apps/desktop/shell/src/desktop/video.rs`: Borderless floating video window (`video`, `__SEAOW_VIDEO__`), Windows 11 DWM fullscreen handling, and `mirror_fullscreen(app, false)` synchronization.
  - `apps/desktop/shell/src/shared/auth/`: Isolated WebView2 profile under `%LOCALAPPDATA%\Seaow\Music\EBWebView` and native `ICoreWebView2Profile2::ClearBrowsingData` cleanup on sign-out.
  - `apps/desktop/shell/src/desktop/startup.rs`: Registry key `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` and `--minimized` launch flag.
  - `apps/desktop/shell/src/desktop/tray.rs` & `apps/desktop/shell/src/desktop/mini.rs`: Windows tray menu and transparent multi-monitor always-on-top `MiniPlayer` (`(origin_x, origin_y)`).
  - `apps/desktop/shell/src/desktop/update.rs`: Minisign-verified updater (`tauri-plugin-updater`) pinned to `https://{cdn,music}.seaow.com/updates/*` and Shadow Updater binary `%LOCALAPPDATA%\Seaow\Music\bin\seaow-music.exe`.
- **Packaging & Publication**:
  - `tools/desktop/build_app.ps1` & `apps/desktop/assets/windows/installer.nsi`: Builds `ptb`, `canary`, and `release` (`SeaowMusic-Setup.exe`) with Minisign signatures (operator signing keys strictly outside the repo under `%USERPROFILE%\.seaow\Seaow Music\signing\`, passphrase via `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) and optional Microsoft Artifact Signing / Authenticode.
  - Linux-to-Windows cross-compilation supported via `cargo-xwin` (`x86_64-pc-windows-msvc`) + `makensis` + `tauri signer sign`.
  - `tools/desktop/deploy_updates.mjs` & `tools/desktop/deploy_updates.ps1` (incl. `-WindowsOnly`): Atomic SSH/SCP publication via `tools/shared/publish_updates_ssh.mjs` to the self-hosted `services/updates/` origin (`https://cdn.seaow.com/updates/<channel>/`).
