# Seaow Music Desktop (Windows & Linux — v2.0.0 Full Native)

Platform guide dedicated exclusively to the **Desktop (Windows & Linux)** builds of **Seaow Music**. Read [CONTRIBUTING.md](../CONTRIBUTING.md), [docs/architecture.md](./architecture.md), and [docs/native_desktop.md](./native_desktop.md) before making changes.

> Keep platform boundaries strict: do not modify Mobile-only directories (`apps/android/`, `tools/android/`, `apps/desktop/shell/src/mobile/`, `apps/desktop/web/src/lib/mobile/`, `apps/desktop/web/src/lib/components/mobile/`) from a Desktop task unless coordinating a `core/` contract change. For Android, see [docs/mobile.md](./mobile.md).

---

## 1. Scope & Architecture

- **Repository**: `https://github.com/aurelienclosson/Music` — **Seaow Music Desktop (`v2.0.0`)**.
- **v2.0.0 Full Native Production Stack (`apps/desktop/native/`, crate `seaowdesktop`, binary `seaowmusic` — full spec in [docs/native_desktop.md](./native_desktop.md))**:
  - Pure-Rust GPU-accelerated single-process Desktop client powered by **`iced 0.13` + `wgpu`** (`tiny-skia` software fallback), embedded static `Google Sans` TTF fonts, unified **`SeaowRuntime`**, **`oxc_parser` + persistent QuickJS-NG (`rquickjs`)** 185 ms JS challenge solver, automatic stereo non-DRM **FLAC/ALAC Lossless** selection on `Quality::High`, on-device **`TasteEngine` Smart Flow** (Anti-15-Skips session pivot, Markov transitions, search re-ranking, `"Pour toi maintenant"` shelf), GPU artwork + WCAG AA contrast, and dynamic **`libmpv` FFI** (`config=no`, `ytdl=no`, in-RAM `seao://` `.seao` v2 decryption).
  - Executes as **1 single `"Seaow Music"` OS process** (~60–85 MB RAM) with **zero WebView2, zero WebKit2GTK, zero Chromium/Crashpad, zero Deno, and zero `yt-dlp`**.
  - Seamlessly reads existing `v1.0.x` `Seaow/Music/{identity.json,master.key}` and `.seao` v2 offline vaults on first launch without re-authentication or re-downloading offline tracks.
- **Legacy Compatibility Shell (`apps/desktop/shell/` + `apps/desktop/web/`)**:
  - Version-aligned and kept compiling cleanly in the Cargo workspace for regression continuity (`manifest_verifier` and web unit tests).
- **Channel Identifiers & Single-Banner `Seaow/Music` Storage Hierarchy** (`core/src/library/paths.rs`, `apps/desktop/native/src/storage/`):
  - **Release** (`com.seaow.music`, aligned across `core/Cargo.toml`, `apps/desktop/native/Cargo.toml`, `apps/desktop/shell/Cargo.toml`, `apps/desktop/shell/tauri.conf.json`, `apps/desktop/web/package.json`):
    - Windows: `%APPDATA%\Seaow\Music` (config) and `%LOCALAPPDATA%\Seaow\Music` (local data, `identity.json`, `master.key`, `taste.json`, `offline/`, `logs/`, `cache/covers/`, single-instance lock, Shadow Updater `bin\seaow-music.exe`). Default NSIS install path: `$LOCALAPPDATA\Programs\Seaow Music`.
    - Linux: `~/.config/Seaow/Music` (`$XDG_CONFIG_HOME/Seaow/Music`) and `~/.local/share/Seaow/Music` (`$XDG_DATA_HOME/Seaow/Music`).
  - **PTB** (`com.seaow.music.ptb`) and **Canary** (`com.seaow.music.canary`): isolated siblings `Seaow/Music PTB` and `Seaow/Music Canary`.
  - **Zero External Directory Leaks**: Never create or pollute `com.seaow.music`, `deno`, `yt-dlp`, or `mpv` directories in `%APPDATA%`, `%LOCALAPPDATA%`, or `$XDG_*`.
  - **Operator Signing Keys**: Stored strictly outside the repository (or invoked via out-of-tree `seaowsign` oracle), with passphrases supplied exclusively via environment variables.
- **Self-Hosted Distribution (`services/updates/`, `cdn.seaow.com` + `music.seaow.com` alias)**:
  - Atomic SSH/SCP publication via `tools/desktop/deploy_updates.mjs` (configured strictly through `SEAOW_DEPLOY_USER`, `SEAOW_DEPLOY_HOST`, `SEAOW_DEPLOY_DIR`).
  - **Windows Native**: Cross-compiled on Linux via `cargo-xwin` (`x86_64-pc-windows-msvc`) and packaged via `tools/desktop/build_native_windows_nsis.sh` + `tools/desktop/native_installer.nsi` (`makensis`, French + English MUI2, bundling strictly `seaow-music.exe`, `libmpv-2.dll`, `libmpv-source.txt`, and `icons/icon.ico` — zero WebView2/Deno/`yt-dlp`), or staged natively on Windows via `tools/desktop/build_native_windows.ps1`, alongside Minisign-signed Shadow Updater binaries (`https://cdn.seaow.com/updates/release/latest.json`).
  - **Linux Native**: Built via `tools/desktop/build_native_linux.sh` producing `seaow-music-native-linux-x86_64` and root-owned `SeaowMusicNative_latest_x86_64.deb` (`Depends: libmpv2 | libmpv1, libc6`, zero WebKit2GTK/Deno/`yt-dlp`).

### Directory Layout

- **Pure Rust Core (`core/src/`)**:
  - `audio/`, `auth/`, `catalog/`, `ytm/`, `resolver/` (`oxc_parser` + QuickJS-NG 185 ms solver, FLAC/ALAC lossless readiness, `InnerTubeStreamResolver`), `taste/` (`TasteEngine` Smart Flow), `offline/` (`.seao` v2 `OfflineManager`), `connect/` (Connect + Listen Together E2E WS), `sync/` (Last.fm HTTP + `AccountSessionGuard`), `library/` (`fs_secure`, `paths`), `runtime.rs` (`SeaowRuntime`), `ffi/`.
- **Production Native Single-Process Desktop Client (`apps/desktop/native/`, see [docs/native_desktop.md](./native_desktop.md))**:
  - `build.rs` & `assets/fonts/`: Windows PE metadata (`"Seaow Music"`), `PerMonitorV2` HiDPI manifest, `icon.ico`, and embedded static `Google Sans` OFL TTFs (`google_sans_{regular,medium,semibold,bold}.ttf`, `OFL.txt`).
  - `src/main.rs` & `src/storage/`: Boot Shadow Updater trampoline (`maybe_delegate_to_shadow_bin`), `--minimized`, single-instance lock, diagnostics logs, and atomic JSON configuration confined inside `Seaow/<channel>`.
  - `src/catalog/mod.rs` & `src/network/`: `SeaowRuntime` adapter, live `iced::Subscription` bridges for Connect and Listen Together WebSockets (`live_ws.rs`), and Last.fm scrobbling.
  - `src/audio/`: Dynamic in-process `libmpv` FFI (`mpv_ffi.rs`: `config=no`, `ytdl=no`, `mpv_client_api_version` arity adaptation, `mpv_wait_event` loop), custom `mpv_stream_cb_add_ro` `seao://` RAM-only decryptor (`seao_stream.rs`), 10-band EQ & loudness filter chain, and headless CI fallback.
  - `src/platform/`: Windows SMTC & Linux MPRIS2 (`media_transport.rs`), autostart & `close_to_tray` (`autostart.rs`), pure-Rust Discord Rich Presence IPC (`discord_ipc.rs`), and `372×128` Mini-Player / `--wid` video surface binding (`window_modes.rs`).
  - `src/updater/`: Minisign + SHA-256 Shadow Updater (`mod.rs`, `staging.rs`, `trampoline.rs`) confined strictly to `Seaow/<channel>/bin`.
  - `src/theme/`, `src/state/`, & `src/ui/`: Espresso Dark & Crema Light tokens, 4-zone WCAG 2.1 cover luminance contrast, GPU artwork & pre-blurred Sanctuary aura (`artwork.rs`), dithered GPU ambient glow (`glow.rs`), zero-WebView2 onboarding (`onboarding.rs` — QR pairing + OS browser cookie import), live catalog/detail/overlay views, 120 Hz `PixelWave` scrubber, 2-tab `Lyrics | Queue` Sanctuary, `372×128` Mini-Player, and `Settings` modal (`"Seaow Music"` exclusively in `Settings -> About`).
- **Desktop Packaging Tooling (`tools/desktop/`)**:
  - `build_native_linux.sh`, `build_native_windows.ps1`, `build_native_windows_nsis.sh`, `native_installer.nsi`, `tests/native_packaging.test.mjs`, `deploy_updates.mjs`.

---

## 2. Design System & Ergonomics ("Espresso x Material 3 Expressive")

- **Proprietary Design System**: Exact Espresso Dark and Crema Light (WCAG AA contrast) token parity (`apps/desktop/native/src/theme/tokens.rs`), static `Google Sans` (SIL OFL 1.1) typography, and unified iconography (`download-done`, `playlist-done` vs `list-plus`, uniform track row actions `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]`).
- **Penpot-First Rule**: Never alter production UI layouts, styles, icons, typography, or visible copy without matching an approved design mockup (see [CONTRIBUTING.md](../CONTRIBUTING.md)).
- **Non-Negotiable Desktop UI Invariants**:
  - **Emblem-only main chrome**: Never display `"Seaow"` or `"Seaow Music"` text in the sidebar, top bar, content views, or Mini-Player (text branding and `"Check for updates"` / `"Install & Restart"` belong exclusively in `Settings -> About`).
  - **Desktop 2-tab player rule**: Desktop exposes strictly **2 player tabs (`Lyrics` and `Queue`)** — never Mobile's `Focus` mode or `Sleep Timer` — alongside inline volume, 120 Hz sinusoidal `PixelWave` progress, and the real OS hostname in the Connect device pill.
  - **Immersive Cover Stage & Luminance Contrast**: Overscanned zero-seam Living Cover Stage with real 4-zone WCAG AA foreground adaptation (`>= 4.5:1` primary text, `>= 3.0:1` secondary pills/controls).

---

## 3. Desktop Security Hardening

- **Hermetic JS Solving & Zero Subprocesses**: `oxc_parser` + persistent QuickJS-NG (`rquickjs`) inside `seaowcore::resolver` (64 MiB memory, 2 MiB stack, 2 s deadline, frozen `location`, zero host FS/net/OS globals) eliminates `deno.exe` and `yt-dlp.exe` completely.
- **In-RAM `.seao` v2 Streaming**: `seao://` custom `libmpv` read-only callback decrypts 64 KiB `ChaCha20-Poly1305` chunks strictly in memory with key/buffer zeroization on drop (zero plaintext temp files, zero loopback HTTP port).
- **Private On-Device `TasteEngine`**: `Seaow/Music/taste.json` is written atomically with `0600` permissions, makes zero network calls, and is wiped immediately on sign-out or account switch.
- **Cryptographic Updates**: Shadow Updater enforces official Seaow Minisign signature verification, SHA-256 digest matching, SemVer monotonicity, and HTTPS pinning to `cdn.seaow.com` / `music.seaow.com`, rejecting any legacy `deno`/`yt-dlp`/`WebView2` artifact.
- **Zero Hardcoded Secrets**: Operator secrets and Minisign passphrases are supplied strictly via out-of-tree environment variables or `seaowsign` — never committed or exposed in UI fields.

---

## 4. Build & Validation Rules

1. **Required Pre-Build Checks** (run sequentially or with isolated `CARGO_TARGET_DIR`):
   ```bash
   TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
   TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
   cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc
   node --test tools/desktop/tests/native_packaging.test.mjs
   pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test
   ```
2. **Native Packaging & Channels**:
   - **Linux**: `bash tools/desktop/build_native_linux.sh --channel ptb|release --no-bump`
   - **Windows (Linux host via `cargo-xwin` + `makensis`)**: `bash tools/desktop/build_native_windows_nsis.sh --exe <seaowmusic.exe> --libmpv <libmpv-2.dll> --libmpv-source <libmpv-source.txt> --version 2.0.0 --out <dir>`
   - **Windows (native host)**: `powershell -ExecutionPolicy Bypass -File tools/desktop/build_native_windows.ps1 -Channel ptb|release -NoBump`
   - **Production (`release`)**: Publish (`node tools/desktop/deploy_updates.mjs`) only upon explicit maintainer request.
