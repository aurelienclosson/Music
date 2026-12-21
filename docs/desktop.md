# Seaow Music Desktop (Windows & Linux — v2.4.0 Unified Flutter Material Design 3)

Platform guide dedicated exclusively to the **Desktop (Windows & Linux)** builds of **Seaow Music**. Read [CONTRIBUTING.md](../CONTRIBUTING.md) and [docs/architecture.md](./architecture.md) before making changes.

> Keep platform boundaries strict: do not modify Mobile-only directories (`apps/flutter/lib/mobile/`, `apps/flutter/android/`, `apps/android/`, `tools/android/`) from a Desktop task unless coordinating a `core/` or shared Flutter contract change. For Android, see [docs/mobile.md](./mobile.md).

---

## 1. Scope & Architecture

- **Repository**: `https://github.com/aurelienclosson/Music` — **Seaow Music Desktop (`v2.4.0`)**.
- **v2.4.0 Unified Flutter Material Design 3 Desktop Stack (`apps/flutter/lib/desktop/` + `apps/flutter/{windows,linux}/runner/` + `core/src/desktop/`)**:
  - **UI & Graphics**: Unified Flutter 3.50 Material Design 3 (`useMaterial3: true`), bundled static `Google Sans` (`400/500/600/700`), strict **Espresso Dark** (`#161210` / `#F2B880`) & **Crema Light** (`#FFF8F4` / `#784922`) + System theme, GPU `ClipRRect`/`ClipOval`, borderless tonal PlayerBar, 5-layer GPU Sanctuary dissolve with zero vertical seam, `PixelWaveScrubber`, and full-fill `372×128` Mini-Player.
  - **Pure-Rust Desktop Engine (`core/src/desktop/`, exposed via `seaow_c_invoke` on background Dart Isolate)**: Dynamic in-process `libmpv` FFI (`config=no`, `ytdl=no`, `vo=null`, mpv 0.38+ arity guard) + RAM-only `seao://` AEAD stream callback + lazy dual-deck equal-power crossfade + headless `SimulatedDeck`, ephemeral system Chromium CDP Google sign-in (zero WebView2), `souvlaki` SMTC (with deferred Win32 `HWND` binding) & MPRIS2, off-UI-thread Discord Rich Presence IPC, `SingleInstanceGuard` + `wakeup.signal`, channel-isolated autostart, and O(1)-RAM Minisign+SHA-256 background self-updater.
  - **Lean Native C++ Runners (`MethodChannel("com.seaow.music/desktop_window")`)**:
    - **Windows (`apps/flutter/windows/runner/`)**: Win11 `DWMWA_WINDOW_CORNER_PREFERENCE` rounded corners, frameless `WM_NCCALCSIZE`, raw `HWND` export for `souvlaki` SMTC, `SW_RESTORE`-before-resize `372×128` Mini-Player, `WM_CLOSE` interception, and idempotent `Shell_NotifyIconW` system tray.
    - **Linux (`apps/flutter/linux/runner/`)**: Frameless GTK3 (`1440×900`, `860×540` min), `gtk_window_unmaximize` before `372×128` Mini-Player lock, `delete-event` interception, and dynamic `dlopen` `libayatana-appindicator3` tray gated on `org.kde.StatusNotifierWatcher`.
  - **Storage Confinement (`Seaow/Music`)**: `%APPDATA%\Seaow\Music` & `%LOCALAPPDATA%\Seaow\Music` (Windows), `$XDG_CONFIG_HOME/Seaow/Music` & `$XDG_DATA_HOME/Seaow/Music` (Linux), reading existing `v1.0.x`/`v2.3.0` `identity.json`, `master.key`, `taste.json`, `settings.json` (`keepInTray: false` default), and `.seao` v2 offline vaults seamlessly.
- **Fast Windows CI & Local Zero-Trust Packaging**:
  - `.github/workflows/build_flutter_windows.yml` (`timeout-minutes: 15`, cached Flutter `3.50.0`) runs ONLY `flutter build windows --release` — zero Rust, zero Cargo, zero signing keys on CI.
  - `seaowcore.dll` is cross-compiled locally via `cargo-xwin`, merged with `libmpv-2.dll` + `libmpv-source.txt` and packaged via `tools/desktop/build_flutter_windows_nsis.sh` + `tools/desktop/flutter_installer.nsi` (`makensis`, supporting `SEAOW_UPDATE_RESTART` silent auto-relaunch OTA and self-PID-safe `taskkill`).
  - Linux is packaged via `tools/desktop/build_flutter_linux.sh` into deterministic root-owned `SeaowMusic_latest_x86_64.deb` (`Depends: libmpv2 | libmpv1, libgtk-3-0, libc6`, `/usr/lib/seaow-music/` + `/usr/bin/seaow-music` symlink) and self-extracting `seaow-music-linux-x86_64` (`0700` atomic extraction into `Seaow/Music/bundle/<ver>/`).
  - Legacy `apps/desktop/{native,shell,web}/` and `tools/desktop/build_native_*` remain intact and version-aligned (`2.4.0`) for regression continuity.

---

## 2. Design System & Non-Negotiable Desktop UX Invariants

- **Emblem-only main chrome**: `"Seaow"` / `"Seaow Music"` text appears exclusively in `Settings -> About`.
- **Clean TopBar & Controls**: Search pill with zero magnifying glass icon and zero `"(Ctrl K)"` hint; icon-only Listen Together button with hover tooltip; large optically centered Play triangle inside 100% round `SeaowPlayFab`.
- **Pure audio 2-tab Sanctuary (`Paroles · File d'attente`)**: Zero video/clip toggle, zero `Focus` mode, zero `Sleep Timer`, empty top center, borderless auto-scrolling centered lyrics (`• • •`), and text-scale-aware WCAG AA contrast.
- **Settings Account/Devices**: Removes `"Écouter sur"` / `"Cet ordinateur"`, exposes `"Ajouter un appareil"` (Connect QR + 6-char code) and paired remote devices only, plus Last.fm, Discord RPC, `close_to_tray: false` default, `Français / English` switcher, and discreet `"Réinitialiser mes recommandations"`.
- **Strict Consumer Zero-Jargon Policy**: Zero technical, cryptographic, codec, internal codename, or diagnostic identifiers anywhere in UI.

---

## 3. Build & Validation Rules

```bash
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc
cargo xwin build --release -p seaowcore --target x86_64-pc-windows-msvc
cargo build --release -p seaowcore
(cd apps/flutter && flutter analyze && flutter test)
node --test tools/desktop/tests/native_packaging.test.mjs tools/desktop/tests/flutter_packaging.test.mjs
pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test
```

- **Linux Flutter Packaging**: `bash tools/desktop/build_flutter_linux.sh --channel release --version 2.4.0 --bundle apps/flutter/build/linux/x64/release/bundle --out <dir>`
- **Windows Flutter NSIS Packaging**: `bash tools/desktop/build_flutter_windows_nsis.sh --bundle <merged_win_bundle> --version 2.4.0 --out <dir>`
- **Production (`release`)**: Sign locally via `seaowsign desktop` and publish via `node tools/desktop/deploy_updates.mjs` (verified over HTTPS before tagging).
