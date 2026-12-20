# Seaow Music Tier B Native Desktop Specification (v2.0.0 Full Native)

Production engineering specification for the **v2.0.0 Single-Process / Single-Banner Native Desktop Architecture** of **Seaow Music** on Windows and Linux (`apps/desktop/native/` + `core/`). Read [CONTRIBUTING.md](../CONTRIBUTING.md), [docs/architecture.md](./architecture.md), and [docs/desktop.md](./desktop.md) alongside this specification.

---

## 1. Single-Banner Philosophy

Seaow Music Desktop (`v2.0.0`) enforces a strict **Single-Banner Invariant**:

> **One OS process (`Seaow Music`), one storage hierarchy (`Seaow/Music`), zero browser runtimes, zero external helper processes, and zero scattered `%APPDATA%` / `%LOCALAPPDATA%` or XDG directories.**

### Why Seaow Music Eliminated Multi-Process WebView & CLI Helpers

| Dimension | Legacy Multi-Process Stack (`apps/desktop/shell/` + WebView2) | v2.0.0 Production Native Desktop (`apps/desktop/native/`) |
| :--- | :--- | :--- |
| **OS Processes** | Host binary + `msedgewebview2.exe` (×5 Chromium processes) + `Crashpad` + `deno.exe` + fallback `yt-dlp.exe` | **1 single native process**: `Seaow Music` (`seaow-music` / `seaow-music.exe`) |
| **Steady-State RAM** | ~510+ MB combined (`msedgewebview2.exe` + `Crashpad` ~474 MB, `deno.exe` ~36 MB, plus host) | **~60–85 MB RAM** total (GPU buffers + in-process `libmpv` + `seaowcore`) |
| **UI Rendering** | DOM/CSS inside Chromium WebView2 (Windows) or WebKit2GTK (Linux) | Pure-Rust **`iced 0.13` + `wgpu`** GPU rendering (`tiny-skia` software fallback) |
| **YouTube JS Challenges** | WebWorker solver or external `deno.exe` subprocess | In-process **`oxc_parser` AST + persistent QuickJS-NG (`rquickjs`)** (**~185 ms cold**, **< 5 ms warm**) |
| **Audio / Demux Engine** | Dynamic `libmpv` + external `yt-dlp` CLI fallback | In-process dynamic **`libmpv` FFI** (`config=no`, `ytdl=no`, in-RAM `seao://` callback, stereo FLAC/ALAC Lossless ready) |
| **Personalization** | Static shuffle / remote feed order only | On-device **`TasteEngine` Smart Flow** (< 1 ms, Anti-15-Skips pivot, Markov transitions, search re-ranking) |
| **Filesystem Footprint** | Risk of external folders (`com.seaow.music`, `deno`, `yt-dlp`, `mpv`) | **100% confined** under `Seaow/Music` (`Music PTB` / `Music Canary` for preview channels) |
| **Installer Dependency** | Requires Microsoft Edge WebView2 Runtime (`webkit2gtk-4.1` on Linux) | **Zero WebView2 / WebKit2GTK / Deno / yt-dlp** — single binary + `libmpv` only |

### Process & Task Manager Identity

- **Single Branded Process**: On Windows, `apps/desktop/native/build.rs` embeds Win32 PE version resources (`ProductName = "Seaow Music"`, `FileDescription = "Seaow Music"`, `CompanyName = "Seaow"`, `LegalCopyright = "Copyright © 2026 Seaow"`) with `icon.ico` and `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
- **Clean OS Presence**: Windows Task Manager and Linux process monitors display **one** `"Seaow Music"` entry — never `"Microsoft Edge WebView2"`, `"Deno"`, or `"yt-dlp"`.

---

## 2. Crate & Module Architecture

```mermaid
flowchart TD
    UI["apps/desktop/native (seaowdesktop)<br/>iced 0.13 + wgpu + Google Sans TTFs + GPU Artwork + 372x128 Mini-Player"]
    OS["seaowdesktop::platform & updater<br/>SMTC/MPRIS + Autostart + Discord IPC + Minisign Shadow Trampoline"]
    MPV["In-Process libmpv FFI (libloading)<br/>libmpv-2.dll / libmpv.so.2 (config=no, ytdl=no, seao:// RAM stream, --wid)"]
    CORE["core/ (seaowcore :: SeaowRuntime)<br/>Unified Pure-Rust Shared Domain Core"]
    SOLVER["seaowcore::resolver<br/>oxc_parser + Tree-Shaker + Persistent QuickJS-NG (185 ms) + FLAC/ALAC"]
    TASTE["seaowcore::taste<br/>On-Device TasteEngine (Smart Flow Anti-15-Skips + Markov + Search Rerank)"]
    NET["seaowcore::auth, ytm, connect & sync<br/>InnerTube HTTP + v1.0.x Migration + Connect/Together E2E WS + Last.fm"]
    SEAO["seaowcore::offline & library<br/>.seao v2 ChaCha20-Poly1305 OfflineManager + Seaow/Music (0600/0700)"]
    ANDROID["apps/android (Jetpack Compose + Media3)<br/>Direct UniFFI FfiSeaowRuntime (libseaowcore.so)"]

    UI --> OS
    UI --> CORE
    UI --> MPV
    OS --> CORE
    CORE --> SOLVER
    CORE --> TASTE
    CORE --> NET
    CORE --> SEAO
    ANDROID -. "UniFFI (54 methods)" .-> CORE
```

### 2.1 Shared Pure-Rust Domain Core (`core/`, crate `seaowcore`)

`seaowcore` contains zero Tauri, WebView, or UI framework dependencies and powers both `seaowdesktop` and native Android (`libseaowcore.so` via UniFFI):

- **`resolver/`** (default feature `js_solver`):
  - **185 ms `oxc_parser` + Persistent QuickJS-NG (`rquickjs`) Solver (`ast_extract.rs`, `ast_match.rs`, `scope_refs.rs`, `tree_shake.rs`, `sandbox.rs`, `sandbox_bootstrap.rs`, `js_solver.rs`)**: Parses YouTube `base.js` natively in Rust with `oxc_parser`, extracts solver symbols with zero JS codegen, tree-shakes only transitive dependencies by slicing original source bytes, and evaluates inside persistent warm QuickJS-NG worker realms (LRU=4, 64 MiB memory, 2 MiB stack, 2 s interrupt deadline, frozen `location`, automatic raw `H`-filtered fallback). Achieves **~185 ms cold** and **< 5 ms warm** with 100% V8 parity and zero disk/network/process side effects.
  - **Automatic Stereo FLAC/ALAC Lossless Readiness & Failover (`formats.rs`, `innertube.rs`)**: `best_audio` automatically selects the highest-bitrate stereo non-DRM stream on `Quality::High` (including lossless FLAC/ALAC when offered alongside 256 kbps Premium streams) while excluding DRM and multichannel surround codecs (`ec-3`, `ac-3`, `dtse`, `dtsx`, `iamf`) and respecting `Normal`/`Low` bitrate ceilings. `InnerTubeStreamResolver` manages `WEB_REMIX` ↔ `ANDROID_VR` failover and 8 s watch-history `playback_ping_url` verification.
- **`taste/` (`TasteEngine` Smart Flow)**:
  - Learns strictly on-device from implicit signals (`Completed`, `Replayed`, `Liked`, `ManualSearchPick`, `FastSkip`, `LateSkip`) in `< 1 ms`, persisted atomically in `Seaow/Music/taste.json` (`0600`, LRU-capped at 2,000 tracks / 2,000 artists / 16 outgoing Markov edges per track) and wiped cleanly on `AccountSwitched` or `SignedOut`.
  - **Anti-15-Skips Session Pivot**: After 2 consecutive fast skips (`< 12 s` or `< 15%`), activates Session Pivot Mode penalizing skipped artists/tracks/albums while lifting contrasting daypart favorites.
  - **Search Re-Ranking & Local Shelf**: Non-destructively boosts completed/liked favorites and demotes chronically skipped tracks in search results (preserving 100% of catalog results and exact text matches), and builds the local `"Pour toi maintenant"` Home shelf once `>= 3` signals are recorded.
- **`auth/`, `ytm/`, `offline/`, `connect/`, `sync/`, `library/`, `runtime.rs`, `ffi/`**:
  - `SeaowRuntime::open(local_dir, config_dir)` wires `AuthStore` (with automatic v1.0.x `identity.json`/`master.key` migration), `YtmClient` (live Home/Explore/Search/Library/Playlists/Lyrics), `InnerTubeStreamResolver`, `OfflineManager` (`.seao` v2 AEAD chunks + downloads), `TasteEngine`, `ConnectClient` + `TogetherTransport` (`AES-256-GCM`, `PBKDF2-HMAC-SHA256` 210k iterations, monotonic `seq`), and `LastFmHttpClient`.
  - `ffi/` exposes stateful `FfiSeaowRuntime` (54 UniFFI methods) directly to Kotlin (`apps/android/`).

### 2.2 Production Native Single-Process Desktop Application (`apps/desktop/native/`)

```text
apps/desktop/native/
├── Cargo.toml                  # Package seaowdesktop, binary seaowmusic
├── build.rs                    # Windows PE metadata ("Seaow Music"), PerMonitorV2 manifest & icon.ico
├── assets/fonts/               # Embedded static Google Sans OFL TTFs (Regular/Medium/SemiBold/Bold) + OFL.txt
└── src/
    ├── main.rs                 # Entry point, Shadow trampoline, --minimized, embedded Google Sans & window icon
    ├── storage/mod.rs          # Single-banner Seaow/<channel> config/data & atomic JSON store
    ├── catalog/mod.rs          # Arc<SeaowRuntime> facade (zero mock fixtures)
    ├── network/                # Connect & Listen Together E2E state + live iced WS subscriptions (live_ws.rs)
    ├── theme/                  # Espresso Dark / Crema Light tokens.rs & 4-zone WCAG 2.1 luminance contrast.rs
    ├── audio/                  # Dynamic libmpv FFI (mpv_ffi.rs, API arity guard) + in-RAM seao:// (seao_stream.rs)
    ├── platform/               # SMTC/MPRIS2, Autostart/tray, Discord IPC, 372x128 Mini-Player & --wid video
    ├── updater/                # Minisign + SHA-256 Shadow Updater (mod.rs, staging.rs, trampoline.rs)
    ├── state/                  # AppState, actions, catalog_reducers, library, player, navigation, os_runtime
    └── ui/                     # artwork.rs (GPU covers + 3-pass aura), glow.rs (dithered GPU aura),
                                # onboarding.rs (QR + OS browser auth), sidebar, topbar, views, detail_views,
                                # overlays, player_bar, sanctuary, mini_player, settings, settings_panes,
                                # tasks, catalog_tasks, widgets
```

---

## 3. Native UI, Typography, Contrast & Audio Invariants

1. **Espresso Dark & Crema Light Token Parity (`src/theme/tokens.rs`)**: Exact token parity with the Penpot **Desktop UI (Espresso x Material 3 Expressive)** design system and embedded static `Google Sans` (SIL OFL 1.1) TTFs (`include_bytes!`).
2. **Real 4-Zone GPU Artwork & WCAG AA Contrast (`src/ui/artwork.rs`, `src/theme/contrast.rs`)**: Async cover loader prioritizes RAM-decrypted `.seao` offline covers before confined `cache/covers/` and allowlisted HTTPS fetches, generating a 3-pass pre-blurred `64×64` Sanctuary aura and 4-zone (`top`, `right`, `bottom`, `overall`) WCAG 2.1 luminance samples (`>= 4.5:1` primary ink, `>= 3.0:1` secondary pills).
3. **120 Hz Sinusoidal `PixelWave` & Desktop 2-Tab `Lyrics | Queue` Rule**: Floating `PlayerBar` and `372×128` Mini-Player render a smooth 120 Hz Canvas `PixelWave` scrubber; both the right dock and fullscreen Sanctuary expose **strictly 2 tabs (`Lyrics` and `Queue`)** — never Mobile's `Focus` or `Sleep Timer`.
4. **Zero Brand Text in Main Chrome & Zero AI / API Key UI**: `"Seaow Music"` appears exclusively in `Settings -> About` alongside `"Check for updates"` and `"Install & Restart"`.
5. **In-RAM `.seao` v2 `libmpv` Protocol (`src/audio/seao_stream.rs`, `src/audio/mpv_ffi.rs`)**: Registers custom read-only `mpv_stream_cb_add_ro` (`seao://<track_id>`) decrypting 64 KiB `ChaCha20-Poly1305` chunks strictly in RAM with key/buffer zeroization on drop (zero plaintext disk, zero localhost HTTP). Adapts `loadfile` arity to `mpv_client_api_version` (`<= 0.37` vs `>= 0.38`) and hardcodes `config=no`, `ytdl=no`, `load-scripts=no`.
6. **Zero-WebView2 Onboarding (`src/ui/onboarding.rs`)**: Supports both Seaow Connect QR Canvas (`qrcode`) / 6-character pairing and OS default browser launch (`ShellExecuteW` / `xdg-open`, pinned via `is_trusted_auth_navigation`) + masked cookie verification via `SeaowRuntime::verify_and_commit_cookies`.

---

## 4. Single-Banner Storage & Zero-Leak Confinement Matrix

| Subsystem | Allowed `Seaow/<channel>` Location | Eliminated External Path / Process |
| :--- | :--- | :--- |
| **User Settings & Auth** | `%APPDATA%\Seaow\<channel>\` / `~/.config/Seaow/<channel>/` (`0600`/`0700`) | `%APPDATA%\com.seaow.music` / `~/.config/com.seaow.music` |
| **Offline `.seao` v2 Vault** | `%LOCALAPPDATA%\Seaow\<channel>\offline\` / `~/.local/share/Seaow/<channel>/offline/` | Plaintext temp files or localhost HTTP exposure |
| **On-Device Taste Profile** | `%LOCALAPPDATA%\Seaow\<channel>\taste.json` (`0600`, wiped on sign-out) | Remote telemetry or third-party AI APIs |
| **Shadow Updater Staging** | `%LOCALAPPDATA%\Seaow\<channel>\bin\` / `~/.local/share/Seaow/<channel>/bin/` | Bundled `deno.exe`, `yt-dlp.exe`, or `WebView2Loader.dll` |
| **Logs, Covers & Lock** | `%LOCALAPPDATA%\Seaow\<channel>\{logs,cache/covers,instance.lock}` | Global `/tmp` user logs or root AppData files |
| **JS Challenge Solver** | In-memory `oxc_parser` + QuickJS-NG (`rquickjs`, zero disk cache) | `deno.exe` subprocess & `%LOCALAPPDATA%\deno` |
| **Media Engine (`libmpv`)** | In-process FFI (`config=no`, `ytdl=no`, `seao://`, `vo=null` / `--wid`) | `%APPDATA%\mpv`, `~/.config/mpv`, or `yt-dlp` hook |

---

## 5. Production Packaging Pipeline (v2.0.0)

All native packaging scripts keep tracked source manifests (`Cargo.toml`) immutable and refuse forbidden legacy artifacts:

1. **Linux Native Packager (`tools/desktop/build_native_linux.sh`)**:
   - Builds `seaow-music-native-linux-x86_64` and deterministic root-owned `SeaowMusicNative_latest_x86_64.deb` (`Depends: libmpv2 | libmpv1, libc6`, strictly zero `libwebkit2gtk`, `deno`, or `yt-dlp`) + `SHA256SUMS` under `apps/desktop/assets/linux/out_native/<channel>/`.
2. **Linux-Host Windows NSIS Installer Builder (`tools/desktop/build_native_windows_nsis.sh` + `tools/desktop/native_installer.nsi`)**:
   - Invocation: `tools/desktop/build_native_windows_nsis.sh --exe <path> --libmpv <path> --libmpv-source <path> --version <ver> --out <dir>`.
   - Builds `SeaowMusic_<ver>_x64-setup.exe` via `makensis` (French + English MUI2, per-user `$LOCALAPPDATA\Programs\Seaow Music`, Start Menu + Desktop shortcuts, Uninstall registry entry, stops running `seaow-music.exe` before upgrade, launches `seaow-music.exe` on finish).
   - Installs **strictly 4 files**: `seaow-music.exe`, `libmpv-2.dll`, `libmpv-source.txt`, and `icons/icon.ico`, explicitly refusing `WebView2Loader.dll`, `MicrosoftEdgeWebview2Setup.exe`, `deno.exe`, and `yt-dlp.exe`.
3. **Windows-Host Native Packager (`tools/desktop/build_native_windows.ps1`)**:
   - Stages `SeaowMusic.exe` (`-PTB` / `-Canary`) + `libmpv-2.dll` + `SHA256SUMS` under `apps/desktop/assets/windows/out_native/<channel>/` with optional out-of-tree Minisign signing.
4. **Automated Hermetic Packaging Verification (`tools/desktop/tests/native_packaging.test.mjs`)**:
   - Validates Linux `.deb` generation across `ptb`/`canary`/`release`, Windows PowerShell static invariants, and Linux-host NSIS compilation + forbidden-artifact refusal.

---

## 6. Verification Suite

```bash
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc
bash -n tools/desktop/build_native_linux.sh
bash -n tools/desktop/build_native_windows_nsis.sh
node --test tools/desktop/tests/native_packaging.test.mjs
```
