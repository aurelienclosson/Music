# Seaow Music Desktop (Windows & Linux — v2.3.0 Full Native)

Platform guide dedicated exclusively to the **Desktop (Windows & Linux)** builds of **Seaow Music**. Read [CONTRIBUTING.md](../CONTRIBUTING.md), [docs/architecture.md](./architecture.md), and [docs/native_desktop.md](./native_desktop.md) before making changes.

> Keep platform boundaries strict: do not modify Mobile-only directories (`apps/android/`, `tools/android/`, `apps/desktop/shell/src/mobile/`, `apps/desktop/web/src/lib/mobile/`, `apps/desktop/web/src/lib/components/mobile/`) from a Desktop task unless coordinating a `core/` contract change. For Android, see [docs/mobile.md](./mobile.md).

---

## 1. Scope & Architecture

- **Repository**: `https://github.com/aurelienclosson/Music` — **Seaow Music Desktop (`v2.3.0`)**.
- **v2.3.0 Full Native Production Stack (`apps/desktop/native/`, crate `seaowdesktop`, canonical Windows executable `seaow-music.exe`, Linux `seaow-music-linux-x86_64` — full spec in [docs/native_desktop.md](./native_desktop.md))**:
  - Pure-Rust GPU-accelerated single-process Desktop client powered by **`iced 0.13` + `wgpu`** (`tiny-skia` software fallback), embedded static `Google Sans` (`400/500/600/700`) TTF fonts, unified **`SeaowRuntime`**, **`oxc_parser` + persistent QuickJS-NG (`rquickjs`)** 185 ms JS challenge solver, automatic stereo non-DRM **FLAC/ALAC Lossless** selection on `Quality::High`, on-device **`TasteEngine`** (`ListeningContext::new(local_hour)` daypart scoring, `reset_taste_profile`, Anti-15-Skips session pivot, Markov transitions, search re-ranking, `"For You"` / `"Pour vous"` shelf), `2×` HiDPI Lanczos3 analytical-SDF rounded cover/banner rendering, `256×256` `f32` blur + IGN-dithered Sanctuary aura & 2D-feathered `75%` stage with localized WCAG AA scrim, and dynamic **`libmpv` FFI** (`vo=null`, `config=no`, `ytdl=no`, volume-ramp crossfade, in-RAM `seao://` `.seao` v2 decryption).
  - Executes as **1 single `"Seaow Music"` OS process** (~60–85 MB RAM) with **zero WebView2, zero WebKit2GTK, zero Chromium/Crashpad, zero Deno, and zero `yt-dlp`**.
  - Seamlessly reads existing `v1.0.x` `Seaow/Music/{identity.json,master.key}`, backward-compatible `#[serde(default)]` `taste.json`, and `.seao` v2 offline vaults on upgrade without re-authentication or re-downloading offline tracks.
- **Pre-WebView Reference UI (`apps/desktop/web/`) & Legacy Workspace Shim (`apps/desktop/shell/`)**:
  - `apps/desktop/web/` serves as the pre-WebView SvelteKit UX, rounded M3 geometry, and Espresso/Crema CSS design-token reference; `apps/desktop/shell/` is retained solely for Cargo workspace / `manifest_verifier` regression continuity.
- **Channel Identifiers & Single-Banner `Seaow/Music` Storage Hierarchy** (`core/src/library/paths.rs`, `apps/desktop/native/src/storage/`):
  - **Release** (`com.seaow.music`):
    - Windows: `%APPDATA%\Seaow\Music` (config) and `%LOCALAPPDATA%\Seaow\Music` (`identity.json`, `master.key`, `taste.json`, `offline/`, `logs/`, `cache/covers/`, `instance.lock`, `wakeup.signal`, confined temporary files, and canonical Shadow Updater `bin\seaow-music.exe` superseding/cleaning legacy `SeaowMusic.exe` or `seaowmusic.exe`). Default NSIS install path: `$LOCALAPPDATA\Programs\Seaow Music`.
    - Linux: `~/.config/Seaow/Music` (`$XDG_CONFIG_HOME/Seaow/Music`) and `~/.local/share/Seaow/Music` (`$XDG_DATA_HOME/Seaow/Music`).
  - **PTB** (`com.seaow.music.ptb`) and **Canary** (`com.seaow.music.canary`): isolated siblings `Seaow/Music PTB` and `Seaow/Music Canary`.
  - **Zero External Directory Leaks**: Never create or pollute `com.seaow.music`, `deno`, `yt-dlp`, `mpv`, or OS `temp_dir` paths outside `Seaow/<channel>`.
  - **Operator Signing Keys**: Stored strictly outside the repository and invoked via the Zero-Trust `seaowsign` oracle (`desktop`, `discordid`).
- **Self-Hosted Distribution (`services/updates/`, `cdn.seaow.com` + `music.seaow.com` alias)**:
  - Atomic publication via `tools/desktop/deploy_updates.mjs` (configured strictly through `SEAOW_DEPLOY_USER`, `SEAOW_DEPLOY_HOST`, `SEAOW_DEPLOY_DIR`, verified live over HTTPS before tagging).
  - **Windows Native**: Cross-compiled via `cargo-xwin` (`x86_64-pc-windows-msvc`) and packaged via `tools/desktop/build_native_windows_nsis.sh` + `tools/desktop/native_installer.nsi` (`makensis`, French + English MUI2, terminating all historical `.exe` names, purging stale shadow `bin/` and legacy `EBWebView`/`deno`/`yt-dlp` residue, and installing strictly `seaow-music.exe`, `libmpv-2.dll`, `libmpv-source.txt`, and `icons/icon.ico`), publishing `seaow-music-windows-x64.exe` and `SeaowMusic_<version>_x64-setup.exe` (`https://cdn.seaow.com/updates/release/latest.json`).
  - **Linux Native**: Built via `tools/desktop/build_native_linux.sh` producing **`seaow-music-linux-x86_64`** and root-owned **`SeaowMusic_latest_x86_64.deb`** (`Depends: libmpv2 | libmpv1, libc6`, matching `tools/desktop/deploy_updates.mjs`).

### Directory Layout

- **Pure Rust Core (`core/src/`)**:
  - `audio/`, `auth/`, `catalog/` & `ytm/` (authoritative `has_video_clip`, localized errors), `resolver/` (`oxc_parser` + QuickJS-NG 185 ms solver, FLAC/ALAC lossless selection), `taste/` (daypart `ListeningContext::new(local_hour)` + `reset_taste_profile`), `offline/` (`.seao` v2 `OfflineManager`), `connect/` (Connect + unified `TogetherRoomSession` with checksummed `XXXX-XXXXX` invite codes & `Transport`/`Seek`/`Track`/`Queue` sync), `sync/` (Last.fm `auth.getMobileSession` + `AccountSessionGuard`), `library/` (`fs_secure`, `paths`), `runtime.rs`, `ffi/`.
- **Production Native Single-Process Desktop Client (`apps/desktop/native/`, see [docs/native_desktop.md](./native_desktop.md))**:
  - `build.rs` & `assets/fonts/`: Windows PE metadata (`"Seaow Music"`), `PerMonitorV2` HiDPI manifest, `icon.ico`, and embedded static `Google Sans` OFL TTFs (`google_sans_{regular,medium,semibold,bold}.ttf`, `OFL.txt`).
  - `src/main.rs` & `src/storage/`: Boot Shadow Updater trampoline (`maybe_delegate_to_shadow_bin`), default `close_to_tray: false` (`✕` quits cleanly; never launches hidden without an active tray icon), confined `SingleInstanceGuard` (`instance.lock` + `wakeup.signal` polled every `250ms` to restore and focus the running window on relaunch), and confined `Seaow/<channel>` storage/temp helpers.
  - `src/catalog/mod.rs` & `src/network/`: `SeaowRuntime` adapter, live `iced::Subscription` WebSocket bridges (`live_ws.rs`), unified `TogetherRoomSession`, and Last.fm session persistence.
  - `src/audio/`: Dynamic in-process `libmpv` FFI (`mpv_ffi.rs`: `vo=null`, `config=no`, `ytdl=no`, API arity guard), custom `seao://` RAM decryptor (`seao_stream.rs`), 10-band EQ, loudness normalization, and volume-ramp crossfade.
  - `src/platform/`: Windows 11 DWM rounded window corners (`DWMWA_WINDOW_CORNER_PREFERENCE`), Win32 `HWND` SMTC rebinding & foreground wakeup restore, Linux MPRIS2 (`media_transport.rs`), autostart & optional real native system tray icon (`autostart.rs`), off-UI-thread Discord Rich Presence IPC (`discord_ipc.rs`), and `372×128` Mini-Player (`window_modes.rs`).
  - `src/updater/`: Streaming background Shadow Updater (`mod.rs`, `staging.rs`, `trampoline.rs`) with `10s` connect / `15s` manifest / `300s` streaming binary download with progress, silent auto-stage `3s` after launch, 1-click `"Update and restart"` (`"Mettre à jour et redémarrer"`) pill + retry CTA, dropping `SingleInstanceGuard` before spawning the verified update binary, `8s` lock-release backoff in `trampoline.rs`, and `.old.<pid>` Windows rename fallback.
  - `src/theme/`, `src/state/`, & `src/ui/`: **Espresso Dark** (`#161210` / `#F2B880`) & **Crema Light** (`#FFF8F4` / `#784922`) tokens, `2×` Lanczos3 SDF-masked rounded covers/banners (`artwork.rs`), `256×256` `f32`+IGN-dithered Sanctuary aura (`glow.rs`) & 2D-feathered `75%` stage with localized WCAG AA scrim, 1-click Google Sign-In + Connect QR / 6-character phone pairing (`onboarding.rs` — zero manual cookie/`authuser` import), hover-only frosted card Play buttons, unified sortable track table with `ılı` equalizer, multi-column Library grids (`Playlists · Songs · Albums · Artists · Downloaded` + sort), anchored `Devices` & `Account` popovers, `60Hz` visible-only animation ticks, pure 2-tab `Lyrics | Queue` Sanctuary (borderless auto-scrolling centered lyrics with `• • •` dots, hidden scrollbars, zero video/clip toggle), `Français / English` selector, Last.fm sign-in, discreet `"Reset my recommendations"`, 2-step offline purge confirmation, and 100% consumer zero-jargon FR/EN copy.
- **Desktop Packaging Tooling (`tools/desktop/`)**:
  - `build_native_linux.sh`, `build_native_windows.ps1`, `build_native_windows_nsis.sh`, `native_installer.nsi`, `tests/native_packaging.test.mjs`, `deploy_updates.mjs`.

---

## 2. Design System & Ergonomics ("Espresso x Material 3 Expressive")

- **Tokens, Typography & Rounded M3 Geometry**: **Espresso Dark** (`#161210` / `#F2B880`) and **Crema Light** (`#FFF8F4` / `#784922`) token parity, bundled `Google Sans` (`400/500/600/700`), `CircleShape` pills, **100% round Play/Pause buttons**, analytical-SDF rounded artwork (`card 16px`, `thumb 8..11px`, `circle 50%`, `28px` Hero & `24px` Explore banners), and Penpot-first parity (`Seaow Music · Desktop UI`).
- **Non-Negotiable Desktop UX Invariants**:
  - **Emblem-only main chrome**: `"Seaow"` / `"Seaow Music"` text appears exclusively in `Settings -> About`.
  - **Pure audio 2-tab Sanctuary (`Lyrics | Queue`)**: Desktop exposes strictly 2 player tabs (`Lyrics` and `Queue`) — zero video/clip toggle, zero `Focus` mode, and zero `Sleep Timer` — with borderless centered auto-scrolling lyrics and localized WCAG AA foreground contrast.
  - **Strict Consumer Zero-Jargon Policy**: Zero `.seao v2`, `ChaCha20`, `AES-256-GCM`, `Minisign`, `-14 LUFS`, `lavfi`, `rquickjs`, internal codenames, manual cookie/`authuser` forms, raw paths, or `System` diagnostic cards anywhere in the UI.

---

## 3. Desktop Security Hardening

- **Hermetic JS Solving & In-RAM `.seao` v2 Streaming**: In-process `oxc_parser` + bounded QuickJS-NG (`rquickjs`) eliminates `deno.exe` and `yt-dlp.exe`; `seao://` custom `libmpv` callback decrypts 64 KiB `ChaCha20-Poly1305` chunks strictly in RAM with zeroization on drop.
- **Private Storage & Cryptographic Updates**: `taste.json` (`0600`) stays 100% local and wipes on sign-out; the streaming self-updater enforces Seaow Minisign Ed25519 signature verification, SHA-256 digest matching, SemVer monotonicity, and HTTPS pinning to `cdn.seaow.com` / `music.seaow.com`.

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
   - **Windows (Linux host via `cargo-xwin` + `makensis`)**: `bash tools/desktop/build_native_windows_nsis.sh --exe <seaow-music.exe> --libmpv <libmpv-2.dll> --libmpv-source <libmpv-source.txt> --version 2.3.0 --out <dir>`
   - **Windows (native host)**: `powershell -ExecutionPolicy Bypass -File tools/desktop/build_native_windows.ps1 -Channel ptb|release -NoBump`
   - **Production (`release`)**: Sign via `seaowsign desktop` and publish via `node tools/desktop/deploy_updates.mjs` (verified over HTTPS before tagging).
