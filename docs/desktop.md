# Seaow Music Desktop (Windows & Linux)

Platform guide dedicated exclusively to the **Desktop (Windows & Linux)** builds of **Seaow Music**. Read [CONTRIBUTING.md](../CONTRIBUTING.md), [docs/architecture.md](./architecture.md), and [docs/native_desktop.md](./native_desktop.md) before making changes.

> Keep platform boundaries strict: do not modify Mobile-only directories (`apps/desktop/shell/src/mobile/`, `apps/desktop/web/src/lib/mobile/`, `apps/desktop/web/src/lib/components/mobile/`, `apps/android/`, `tools/android/`) from a Desktop task unless coordinating a `shared/` contract change. For Android, see [docs/mobile.md](./mobile.md).

---

## 1. Scope & Architecture

- **Repository**: `https://github.com/aurelienclosson/Music` — **Seaow Music Desktop**.
- **Two-Track Desktop Stack & Single-Banner Convergence** (full spec in [docs/native_desktop.md](./native_desktop.md)):
  - **Tier B Native Single-Process Target (`apps/desktop/native/`, crate `seaowdesktop`, binary `seaowmusic`)**: Pure-Rust GPU-accelerated Desktop client (`iced` `0.13` + `wgpu` + `seaowcore` + in-process `boa_engine` `seaowcore::resolver` + dynamic `libmpv` FFI enforcing `config=no` and `ytdl=no`), executing as **1 single `"Seaow Music"` OS process** (~60–85 MB RAM) with zero WebView2, zero Chromium/Crashpad, zero Deno, and zero `yt-dlp`.
  - **Transitional Tauri Host & Web UI (`apps/desktop/shell/`, `seaow_music_lib` + `apps/desktop/web/`)**: Tauri 2 host + Svelte 5 / Tailwind 4 + `libmpv` (`libmpv-2.dll` / `libmpv.so.2`), hardened for single-banner hygiene (in-app WebWorker JS solver prioritized so `deno.exe` never spawns during Desktop playback; secondary WebView `data_directory` confined under `Seaow/<channel>`; `libmpv` locked to `config=no` and `ytdl=no`; CLI fallbacks confined with `--no-cache-dir` and `DENO_DIR` inside `Seaow/<channel>`).
- **Channel Identifiers & Single-Banner `Seaow/Music` Storage Hierarchy** (`core/src/library/paths.rs`, `apps/desktop/native/src/storage/`, `apps/desktop/assets/windows/installer.nsi`):
  - **Release** (`com.seaow.music`, version source of truth in `apps/desktop/shell/tauri.conf.json`, `apps/desktop/shell/Cargo.toml`, `core/Cargo.toml`, `apps/desktop/web/package.json`):
    - Windows: `%APPDATA%\Seaow\Music` (config) and `%LOCALAPPDATA%\Seaow\Music` (default NSIS install, local data, `offline/`, `logs/`, single-instance lock, `cache/`, transitional `EBWebView/`, Shadow Updater `bin\seaow-music.exe`).
    - Linux: `~/.config/Seaow/Music` (`$XDG_CONFIG_HOME/Seaow/Music`) and `~/.local/share/Seaow/Music` (`$XDG_DATA_HOME/Seaow/Music`).
  - **PTB** (`com.seaow.music.ptb`, `apps/desktop/shell/tauri.ptb.conf.json`, inherits `"version"` from `tauri.conf.json`): `Seaow\Music PTB` / `Seaow/Music PTB`.
  - **Canary** (`com.seaow.music.canary`, `apps/desktop/shell/tauri.canary.conf.json`, inherits `"version"` from `tauri.conf.json`): `Seaow\Music Canary` / `Seaow/Music Canary`.
  - **Zero External Directory Leaks**: Never create or pollute `%LOCALAPPDATA%\com.seaow.music`, `%APPDATA%\com.seaow.music`, `%LOCALAPPDATA%\deno`, `%LOCALAPPDATA%\yt-dlp`, `%APPDATA%\mpv`, `~/.local/share/com.seaow.music`, `~/.cache/deno`, `~/.cache/yt-dlp`, or `~/.config/mpv`.
  - **Operator Signing Keys**: Stored strictly outside the repository (`~/.seaow/Seaow Music/signing/` or `%USERPROFILE%\.seaow\Seaow Music\signing\`), with passwords supplied exclusively through environment variables (`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`).
- **Self-Hosted Distribution (`services/updates/`, `cdn.seaow.com` + `music.seaow.com` alias)**:
  - Atomic SSH/SCP publication via `tools/desktop/deploy_updates.mjs` (or `.ps1`), configured strictly through `SEAOW_DEPLOY_USER`, `SEAOW_DEPLOY_HOST`, and `SEAOW_DEPLOY_DIR`.
  - **Windows**: NSIS installer (`SeaowMusic-Setup.exe`), Minisign-signed updater binary (`seaow-music-windows-x64.exe`), and manifest (`https://cdn.seaow.com/updates/release/latest.json`). Cross-compilation from Linux is supported via `cargo-xwin` + `makensis`.
  - **Linux**: Minisign-signed standalone binary (`seaow-music-linux-x86_64`), `.deb` (`SeaowMusic_latest_x86_64.deb`), `.rpm` / `.AppImage`, Arch `PKGBUILD` / `.SRCINFO`, `com.seaow.music.desktop`, and universal installer `curl -fsSL https://cdn.seaow.com/install.sh | sh`.

### Directory Layout

- **Pure Rust Core (`core/src/`)**:
  - `audio/`: 10-band EQ math, EBU R128 loudness normalization, and equal-power crossfade.
  - `catalog/`: InnerTube models (`model.rs`) and parsers (`parse/`).
  - `resolver/`: In-process pure-Rust `boa_engine` YouTube JS `sig`/`n` challenge solver (`JsChallengeSolver` behind default `js_solver` feature) and shared InnerTube format/failover helpers (`WEB_REMIX` ↔ `ANDROID_VR`, `best_audio`, `best_video_with_ceiling`, `playability_issue`).
  - `connect/`: Seaow Connect domain contracts.
  - `library/`: Secure file helpers (`fs_secure.rs`, `0600`/`0700`) and `Seaow/Music` path rules (`paths.rs`).
  - `offline/`: `.seao` v2 AEAD container and strict media URL allowlists (`seao.rs`).
  - `sync/`: Last.fm signing (`lastfm.rs`).
- **Tier B Native Single-Process Desktop Client (`apps/desktop/native/`, see [docs/native_desktop.md](./native_desktop.md))**:
  - `build.rs`: Embeds Windows PE metadata (`ProductName = "Seaow Music"`, `FileDescription = "Seaow Music"`, `CompanyName = "Seaow"`) and `icon.ico`.
  - `src/main.rs` & `src/storage/`: Single-instance lock, diagnostics logs, and atomic JSON configuration confined strictly inside `Seaow/<channel>`.
  - `src/theme/`: Nocturne & Daylight tokens (`tokens.rs`) and WCAG 2.1 cover luminance contrast math (`contrast.rs`, `>= 4.5:1` primary ink, `>= 3.0:1` secondary pills over bright/silver and dark covers).
  - `src/audio/`: Dynamic in-process `libmpv` FFI (`mpv_ffi.rs`) enforcing `config=no`, `vo=null`, and `ytdl=no`, 10-band EQ & loudness filter chain, and headless CI fallback.
  - `src/state/` & `src/ui/`: Reactive `iced` `0.13` + `wgpu` Sanctuary Desktop v3 interface (`sidebar.rs` emblem-only rail, `topbar.rs`, `views.rs`, `player_bar.rs` with 120 Hz sinusoidal `PixelWave` scrubber and inline volume, `sanctuary.rs` overscanned zero-seam Living Cover Stage and strict 2-tab `Lyrics | Queue` capsule, `settings.rs` housing `"Seaow Music"` text exclusively in `Settings -> About`, and `widgets.rs`).
- **Transitional Desktop Rust Shell (`apps/desktop/shell/src/desktop/`)**:
  - `account_service.rs` / `account_service.js`: Isolated YouTube Music account profile window without main IPC privileges.
  - `mini.rs`: Transparent always-on-top mini-player window (`372×128`, `__SEAOW_MINI__`) with multi-monitor `(origin_x, origin_y)` positioning.
  - `presence.rs`: Discord Rich Presence (overridable via `SEAOW_DISCORD_APP_ID` / `SEAOW_DISCORD_CLIENT_ID`).
  - `preview.rs`: Live sanitized custom-CSS preview window (`__SEAOW_PREVIEW__`).
  - `startup.rs`: Windows registry (`HKCU\...\Run`) and Linux XDG autostart (`~/.config/autostart/`), supporting `--minimized`.
  - `tray.rs`: System tray icon and menu (`closeToTray`).
  - `update.rs`: Minisign-verified Desktop auto-updater (`tauri-plugin-updater`) pinned to `https://{cdn,music}.seaow.com/updates/*` with Shadow Updater binary swapping.
  - `video.rs`: Detached floating video window (`__SEAOW_VIDEO__`) and borderless fullscreen synchronization across Windows DWM and Linux X11 (`mirror_fullscreen(app, false)` on `reset()`/`float()`/`unfloat()`).
- **Transitional Desktop Audio Engine (`apps/desktop/shell/src/shared/{player/,native/,resolve.rs,offline/}`)**:
  - Hardened `libmpv` configuration (`config=no`, `ytdl=no`, `cache-pause-wait=2.0`, `cache-pause-initial=no`, `demuxer-readahead-secs=180` in `32MiB`, `network-timeout=15`, HTTP reconnect via `stream-lavf-o`), bounded mid-track recovery (`MAX_MIDTRACK_RECOVERIES=2` with `TrackMeta::started` / `IgnoreStale` guards), in-app WebWorker JS solver prioritized over `deno` (zero `deno.exe` runtime spawning; CLI fallback confined via `DENO_DIR` inside `Seaow/<channel>/native/deno_cache`), `ANDROID_VR` ↔ `WEB_REMIX` failover, `yt-dlp --no-cache-dir --ignore-config` retry, transparent fallback to WebAudio, and 64 KiB-aligned HTTP `206` offline `.seao` v2 streaming.
- **Desktop Frontend Stores (`apps/desktop/web/src/lib/desktop/`, alias `#desktop/*`)**:
  - `accountServices.ts`, `channel.svelte.ts`, `customCss.svelte.ts`, `discord.ts`, `mini.svelte.ts`, `mini.ts`, `originalCss.ts`, `playerMotion.ts`, `presence.svelte.ts`, `preview.ts`, `sidebarResize.ts`, `tray.svelte.ts`, `updater.svelte.ts` (single-flight `installing` guard), `videoShortcuts.ts`, `window.ts`.
- **Desktop Svelte Components (`apps/desktop/web/src/lib/components/desktop/`, `@media (min-width: 768px) and (min-height: 500px)`)**:
  - `layout/`: `TopBar.svelte`, `Rail.svelte`, `RightColumn.svelte`, `LibraryPanel.svelte`, `SidePanel.svelte`, `LibraryResizer.svelte`, `WindowControls.svelte`, `WindowNav.svelte`.
  - `navigation/`: `HomeHeader.svelte`.
  - `player/`: `PlayerBar.svelte`, `MiniPlayer.svelte`, `QueueDropdown.svelte`, `VideoWindow.svelte`.
  - `dialogs/`: `CssDialog.svelte`, `DesktopDevicesPopover.svelte`, `DesktopLogsDialog.svelte`, `DesktopSleepTimerPopover.svelte`, `DiscordDialog.svelte`, `UpdateDialog.svelte`, `UpdateScreen.svelte`.
  - `cards/`: `DiscordCard.svelte`.
- **Desktop Assets & Build Tools**:
  - `apps/desktop/assets/windows/`: `installer.nsi`.
  - `apps/desktop/assets/linux/`: `install.sh`, `com.seaow.music.desktop`, `Dockerfile.builder`, `run_builder.sh`, `arch/{PKGBUILD,.SRCINFO}`.
  - `tools/desktop/`: `build_app.ps1`, `build_linux.sh`, `deploy_updates.mjs`, `deploy_updates.ps1`, `fetch_playback_deps.ps1`.

---

## 2. Design System & Ergonomics ("Seaow Nocturne & Daylight")

- **Proprietary Design System**: `--seaow-*` tokens in `apps/desktop/web/src/lib/design/tokens.css` (mirrored identically in `apps/desktop/native/src/theme/tokens.rs`), supporting Nocturne (dark) and Daylight (light, WCAG AA contrast) with `Inter` typography (never `Inter Tight`) and unified iconography (`download-done`, `playlist-done` vs `list-plus`, uniform track row actions `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]`).
- **Penpot-First Rule**: Never alter production UI layouts, styles, icons, typography, or visible copy without matching an approved design mockup (see [CONTRIBUTING.md](../CONTRIBUTING.md)).
- **Non-Negotiable Desktop UI Invariants (Web & Native `iced`)**:
  - **Emblem-only main chrome**: Never display `"Seaow"` or `"Seaow Music"` text in the sidebar, top bar, or main screens (text branding and the dedicated `Check for updates` action belong exclusively in `Settings -> About`).
  - **Desktop 2-tab player rule**: Desktop exposes strictly **2 player tabs (`Lyrics` and `Queue`)**—never Mobile's `Focus` mode or `Sleep Timer`—alongside an inline volume slider in `PlayerBar`, 120 Hz sinusoidal `PixelWave` progress, and the real OS hostname in the Connect device pill.
  - **Immersive Cover Stage & Luminance Contrast**: Overscanned zero-seam Living Cover Stage with WCAG AA luminance-adapted foregrounds (`>= 4.5:1` primary text, `>= 3.0:1` secondary pills/controls) over bright/silver and dark artwork.
- **Desktop Shell & Secondary Windows**:
  - Borderless main window (`decorations: false`) guarded by `.seaow-desktop-*` (`min-width: 768px` and `min-height: 500px`).
  - Isolated secondary windows (`MiniPlayer`, `VideoWindow`, `Preview`) with restricted capabilities, safe shortcut handling, and `.data_directory(...)` confined strictly under `Seaow/<channel>/EBWebView` (Windows) or `Seaow/<channel>/webview` (Linux).

---

## 3. Desktop Security Hardening

- **Single-Banner & Sandboxed JS Solving**: Hermetic in-process `boa_engine` JS solver (`seaowcore::resolver`, zero host FS/net/OS globals) in `seaowdesktop` and serialized WebWorker solver priority in `apps/desktop/shell/` eliminate runtime `deno.exe` subprocesses and external AppData directories.
- **Strict CSP**: `script-src 'self'` with zero inline `<script>` tags in `apps/desktop/web/build/index.html` (`bootTheme.js`, `bootCss.js`, `kitBoot.js` externalized by `apps/desktop/web/scripts/externalizeInlineScripts.mjs`).
- **IPC Isolation**: `require_main_window` checks on privileged commands and isolated main capability (`seaow-ui-v1`).
- **Sanitized Custom CSS**: Blocks `@import`, `url(http/https/data/javascript)`, `expression()`, `-moz-binding`, and enforces a 64 KiB maximum size.
- **Offline `.seao` v2 Storage**: Authenticated `ChaCha20-Poly1305` (64 KiB chunks) + `HKDF-SHA256`, `0600`/`0700` permissions, RAM-only decryption, and atomic purge on sign-out.
- **Zero Hardcoded Secrets**: Last.fm credentials (`SEAOW_LASTFM_API_KEY` / `SEAOW_LASTFM_API_SECRET`) and Minisign passphrases are supplied exclusively via environment variables (never CLI arguments or UI fields).

---

## 4. Build & Validation Rules

1. **Required Pre-Build Checks** (run sequentially or with isolated `CARGO_TARGET_DIR` paths):
   ```bash
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo clippy --manifest-path apps/desktop/native/Cargo.toml --all-targets -- -D warnings
   cargo test --manifest-path apps/desktop/native/Cargo.toml
   pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test && pnpm --dir apps/desktop/web build
   node apps/desktop/web/scripts/verifyUiE2e.mjs
   ```
2. **Build Channels**:
   - **Development & verification (default)**: `ptb` channel (`tools/desktop/build_app.ps1 -Channel ptb -NoBump` on Windows, `tools/desktop/build_linux.sh --channel ptb --no-bump` on Linux).
   - **Production (`release`)**: Build and publish (`node tools/desktop/deploy_updates.mjs` or `tools/desktop/deploy_updates.ps1 -Channel release`) only upon explicit maintainer request.
   - Never run `ptb` and `release` builds—or Desktop and Android builds—concurrently against the same workspace `target/` and web build directories.
