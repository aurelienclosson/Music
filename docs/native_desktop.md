# Seaow Music Tier B Native Desktop Specification

Long-term engineering specification for the **Tier B Single-Process / Single-Banner Native Desktop Architecture** of **Seaow Music** on Windows and Linux (`apps/desktop/native/` + `core/`). Read [CONTRIBUTING.md](../CONTRIBUTING.md), [docs/architecture.md](./architecture.md), and [docs/desktop.md](./desktop.md) alongside this specification.

---

## 1. Single-Banner Philosophy

Seaow Music Desktop is engineered around a strict **Single-Banner Invariant**:

> **One OS process (`Seaow Music`), one storage hierarchy (`Seaow/Music`), zero browser runtimes, zero external helper processes, and zero scattered `%APPDATA%` / `%LOCALAPPDATA%` or XDG directories.**

### Why Seaow Music Eliminates Multi-Process WebView & CLI Helpers

Hybrid desktop wrappers couple a native host to an embedded Chromium browser tree and external CLI runtimes. On a standard Windows playback session, that transitional topology incurs heavy process, memory, and filesystem overhead:

| Dimension | Transitional Multi-Process Stack (`apps/desktop/shell/` + WebView2) | Tier B Native Single-Process Target (`apps/desktop/native/`) |
| :--- | :--- | :--- |
| **OS Processes** | Host binary + `msedgewebview2.exe` (×5 Chromium processes) + `Crashpad` + `deno.exe` + fallback `yt-dlp.exe` | **1 single native process**: `Seaow Music` (`seaowmusic` / `SeaowMusic.exe`) |
| **Steady-State RAM** | ~510+ MB combined (`msedgewebview2.exe` + `Crashpad` ~474 MB, `deno.exe` ~36 MB, plus host) | **~60–85 MB RAM** total (GPU command buffers + in-process `libmpv` + `seaowcore`) |
| **UI Rendering** | DOM/CSS inside Chromium WebView2 (Windows) or WebKit2GTK (Linux) | Pure-Rust **`iced` (`0.13`) + `wgpu`** GPU rendering (`tiny-skia` software fallback) |
| **YouTube JS Challenges** | WebWorker solver or external `deno.exe` subprocess | In-process pure-Rust **`boa_engine`** sandbox (`seaowcore::resolver`) |
| **Audio / Demux Engine** | Dynamic `libmpv` + external `yt-dlp` CLI fallback | In-process dynamic **`libmpv` FFI** (`config=no`, `ytdl=no`, zero subprocesses) |
| **Filesystem Footprint** | Risk of external folders (`com.seaow.music`, `deno`, `yt-dlp`, `mpv`) unless explicitly confined | **100% confined** under `Seaow/Music` (`Music PTB` / `Music Canary` for preview channels) |
| **Installer Dependency** | Requires Microsoft Edge WebView2 Runtime on Windows (`webkit2gtk-4.1` on Linux) | **Zero WebView2 / WebKit2GTK dependency** — standalone native binary + `libmpv` |

### Process & Task Manager Identity

- **Single Branded Process**: On Windows, `apps/desktop/native/build.rs` embeds Win32 PE version resources (`ProductName = "Seaow Music"`, `FileDescription = "Seaow Music"`, `CompanyName = "Seaow"`, `LegalCopyright = "Copyright © 2026 Seaow"`) together with the official application icon (`icon.ico`) and `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
- **Clean OS Presence**: Windows Task Manager and Linux process monitors display **one** `"Seaow Music"` entry—never `"Microsoft Edge WebView2"`, `"Deno: A secure runtime for JavaScript and TypeScript"`, or `"yt-dlp"`.

---

## 2. Crate & Module Architecture

```mermaid
flowchart TD
    UI["apps/desktop/native (seaowdesktop)<br/>iced 0.13 + wgpu + Inter + Nocturne/Daylight + 372x128 Mini-Player"]
    OS["seaowdesktop::platform & updater<br/>SMTC/MPRIS + Autostart + Discord IPC + Minisign Shadow Updater"]
    MPV["In-Process libmpv FFI (libloading)<br/>libmpv-2.dll / libmpv.so.2 (config=no, ytdl=no, --wid video surface)"]
    CORE["core/ (seaowcore)<br/>Pure-Rust Shared Domain Core"]
    BOA["seaowcore::resolver<br/>In-Process boa_engine JS Solver + WEB_REMIX/ANDROID_VR"]
    NET["seaowcore::connect & sync<br/>Listen Together AES-256-GCM + PBKDF2 210k + Connect + AccountSessionGuard"]
    SEAO["seaowcore::offline & library<br/>.seao v2 ChaCha20-Poly1305 + Seaow/Music (0600/0700)"]
    ANDROID["apps/android (Jetpack Compose + Media3)<br/>Shared via seaowcore::ffi (UniFFI)"]

    UI --> OS
    UI --> CORE
    UI --> MPV
    OS --> CORE
    CORE --> BOA
    CORE --> NET
    CORE --> SEAO
    ANDROID -. "UniFFI bindings" .-> CORE
```

### 2.1 Shared Pure-Rust Domain Core (`core/`, crate `seaowcore`)

`seaowcore` contains zero Tauri, WebView, or platform UI dependencies and serves Desktop (`seaowdesktop` and transitional `seaow_music_lib`) as well as Native Android (`UniFFI`):

- **`audio/`**: 10-band EQ biquad/lavfi filter math, EBU R128 loudness normalization targets, and equal-power crossfade curves.
- **`catalog/`**: Strongly typed InnerTube domain models (`model.rs`) and deterministic parsers (`parse/`) for Home feeds, Explore charts/spotlights, search results, albums, artists, playlists, synced lyrics, and podcasts.
- **`resolver/`** (default feature `js_solver`):
  - **In-Process `boa_engine` JS Challenge Solver (`JsChallengeSolver`)**: Evaluates the vendored solver bundle and preprocessed YouTube player script inside a hermetic, pure-Rust `boa_engine::Context` (zero C/Clang build dependency, zero child process, zero disk cache). Host filesystem, network, and OS globals are absent; `globalThis.location` is mocked deterministically to `https://www.youtube.com/watch?v=yt-dlp-wins`. Preprocessed player scripts are cached in memory (`Mutex` / `RwLock`) keyed by `player_id`, solving `sig` and `n` throttling parameters via `load_player` and `solve` in milliseconds.
  - **Shared InnerTube Format & Failover Engine (`formats.rs`)**: Exposes `StreamClient` (`WEB_REMIX` ↔ `ANDROID_VR` failover order via `choose_client_order`), `PageConfig` (`parse_config`, `parse_iframe_api_player_path`), `Format`, `best_audio`, `best_video_with_ceiling`, `playability_issue`, `format_playability_error`, and mobile client constants (`MOBILE_CLIENT_VERSION`, `MOBILE_USER_AGENT`).
- **`offline/`**: Authenticated `.seao` v2 encrypted media container (`ChaCha20-Poly1305` in 64 KiB chunks, `HKDF-SHA256` key derivation, 64 KiB-aligned HTTP `206` resume, strict media host allowlists, RAM-only decryption, atomic purge on logout).
- **`library/`**: Single-banner `Seaow/Music` storage path resolution (`paths.rs`) across Windows, Linux, and Android, paired with hardened `0600` (file) and `0700` (directory) creation helpers (`fs_secure.rs`).
- **`connect/`**:
  - **Listen Together E2E Cryptography (`together_e2e.rs`)**: Pure-Rust authenticated **`AES-256-GCM`** room encryption binding room-specific AAD (`room_id`, protocol version, and sender identity) into every 96-bit-nonce AEAD envelope. High-entropy 256-bit room keys are derived via `HKDF-SHA256`, short human room codes are derived via **`PBKDF2-HMAC-SHA256` with `210,000` iterations**, and monotonic sequence tracking (`seq: u64` / `ReplayWindow`) strictly rejects duplicate, regressed, tampered, or cross-room frames.
  - **Seaow Connect Wire Protocol & Handoff State Machine (`protocol.rs`, `mod.rs`)**: Strongly typed `serde` JSON wire frames for `api.seaow.com` (`DeviceDescriptor`, `DevicePlatform`, `PlaybackSnapshot`, `ConnectClientFrame`, `ConnectServerFrame`, remote transport commands `Play`, `Pause`, `Seek`, `SkipNext`, `SkipPrev`, `SetVolume`, `TransferHere`), control-character-stripped 64-char device hostname sanitization, and deterministic `ConnectSessionState` tracking `Local` vs `Remote` active targets with monotonic timestamps so stale remote updates never overwrite newer local user actions.
- **`sync/`**:
  - **Atomic Account Session & Offline Epoch Guard (`account_guard.rs`)**: Pure-Rust `AccountSessionGuard` enforcing in-memory account verification *before* committing `identity.json` or rotating `session_epoch`, signalling `.seao` v2 offline vault purge strictly on verified cross-account switches (`account_id` mismatch) or explicit sign-out while rolling back atomically on failed verification.
  - **Last.fm Scrobbling (`lastfm.rs`)**: Deterministic signature generation and parameter allowlists.
- **`ffi/`**: `UniFFI` interface (`seaowcore_bindgen`) exposing `seaowcore` (including `resolver`, `connect`, and `sync` primitives) directly to Native Android (Kotlin + Jetpack Compose + Media3) and future iOS targets.

### 2.2 Native Single-Process Desktop Application (`apps/desktop/native/`, crate `seaowdesktop`)

`seaowdesktop` produces the native `seaowmusic` (`SeaowMusic.exe`) executable using pure Rust (`iced` `0.13`, `wgpu`, `tiny-skia`, `tokio`, `libloading`, `minisign-verify`):

```text
apps/desktop/native/
├── Cargo.toml                  # Package seaowdesktop, binary seaowmusic
├── build.rs                    # Windows PE metadata ("Seaow Music") & icon embedding
└── src/
    ├── main.rs                 # Entry point, --minimized boot arg, Seaow/Music lock & logs/
    ├── storage/
    │   └── mod.rs              # Single-banner Seaow/<channel> config/data & atomic JSON store
    ├── catalog/
    │   └── mod.rs              # In-process boa_engine resolver, catalog parsers & .seao RAM bridge
    ├── theme/
    │   ├── mod.rs              # Theme selection (System / Daylight / Nocturne)
    │   ├── tokens.rs           # Exact colour & surface parity with tokens.css
    │   └── contrast.rs         # WCAG 2.1 relative luminance & adaptive cover stage palette
    ├── audio/
    │   ├── mod.rs              # Playback controller, 10-band EQ & loudness filter chain
    │   └── mpv_ffi.rs          # Dynamic libmpv loader (config=no, ytdl=no, vo=null <-> --wid gpu)
    ├── platform/
    │   ├── mod.rs              # Unified OS shell integration facade
    │   ├── media_transport.rs  # Windows SMTC & Linux MPRIS2 (org.mpris.MediaPlayer2.SeaowMusic)
    │   ├── autostart.rs        # Registry HKCU\...\Run & XDG autostart (--minimized, close_to_tray)
    │   ├── discord_ipc.rs      # Pure-Rust binary-framed Discord Rich Presence IPC (zero C/subprocess)
    │   └── window_modes.rs     # Standard <-> 372x128 Mini-Player & VideoSurfaceBinder (--wid)
    ├── updater/
    │   └── mod.rs              # Minisign + SHA-256 Shadow Updater confined to Seaow/<channel>/bin
    ├── state/
    │   ├── mod.rs              # Root reactive application state & async command routing
    │   ├── navigation.rs       # View router, history stack, Ctrl+K global search
    │   ├── player.rs           # Transport, queue, synced lyrics, 2-tab Lyrics | Queue state
    │   └── library.rs          # Playlists, likes, offline .seao index, Connect hostname
    └── ui/
        ├── mod.rs              # Root layout shell, Mini-Player router & shortcut dispatch
        ├── mini_player.rs      # Compact 372x128 always-on-top Mini-Player (zero brand text)
        ├── sidebar.rs          # Resizable rail, Canvas waveform emblem (zero brand text)
        ├── topbar.rs           # Nav arrows, Search pill, Listen Together, frameless controls
        ├── views.rs            # Home spotlight, Explore, 7-tab Library, Collection, Artist
        ├── player_bar.rs       # Floating dock, 120 Hz PixelWave scrubber, inline volume
        ├── sanctuary.rs        # Expanded Sanctuary player & zero-seam Living Cover Stage
        ├── settings.rs         # Modal (sole home of "Seaow Music" text in Settings -> About)
        └── widgets.rs          # Optical pills, uniform [♥] [≣+/≣✓] [⋮] track row controls
```

---

## 3. Native UI, Typography, Contrast & Audio Invariants

Every product and design rule from [CONTRIBUTING.md](../CONTRIBUTING.md) and the validated Penpot **Desktop UI v3 ("Le Sanctuaire Sonore")** system applies identically in `seaowdesktop`:

1. **Nocturne & Daylight Token Parity (`src/theme/tokens.rs`)**:
   - **Nocturne (Dark)**: `#09090b` background, `#0c0c0f` sidebar, `#141419` surface container, `#fa2d48` crimson primary accent, `#f5f5f7` primary ink, `#a1a1ae` muted ink.
   - **Daylight (Light)**: `#f8f8fa` background, `#f3f3f6` sidebar, `#ffffff` lowest container, `#d6002f` crimson primary accent, `#111116` primary ink, `#575762` muted ink.
   - **Typography**: `Inter` everywhere (never `Inter Tight`), optically centered button/pill labels, and descender-safe line heights (`1.2..1.25`).
2. **Luminance-Aware WCAG AA Cover Contrast (`src/theme/contrast.rs`)**:
   - Immersive headers and the Expanded Sanctuary Player sample cover RGB zones (`top`, `right`, `bottom`) and compute WCAG 2.1 relative luminance (`contrast_ratio`, `adaptive_stage_palette`).
   - Primary body, active lyric, and active queue ink automatically enforces **`>= 4.5:1`** contrast, while secondary pills, timestamps, and muted labels enforce **`>= 3.0:1`** contrast—preventing washed-out light-on-light text over bright or silver covers (e.g., `[205, 208, 212]`) and illegible dark-on-dark text over deep covers.
3. **Overscanned Zero-Seam Living Cover Stage (`src/ui/sanctuary.rs`)**:
   - Fullscreen Sanctuary renders an overscanned, continuously animated multi-stop Living Cover Canvas behind a centered `Song | Clip` (`Track | Clip`) top mode pill—eliminating framed square album boxes, cropped portrait subjects, and hard geometric seams.
4. **120 Hz Sinusoidal `PixelWave` Scrubber (`src/ui/player_bar.rs` & `src/ui/mini_player.rs`)**:
   - GPU Canvas-rendered sinusoidal progress wave driven smoothly at display refresh rate while playing, paired with an inline crimson volume slider, `[♥] [≣+/≣✓]` actions, `Lyrics` and `Queue` toggles, and the `● <Hostname>` Connect output badge populated from the real OS hostname.
5. **Desktop 2-Tab `Lyrics | Queue` Rule**:
   - Both the `340px` docked right side panel and the fullscreen Sanctuary bottom capsule expose **strictly 2 tabs: `Lyrics` and `Queue`**. Mobile-only `Focus` mode and `Sleep Timer` never appear on Desktop.
6. **Zero Brand Text in Main Chrome / Mini-Player & Zero AI / API Key UI**:
   - The sidebar renders only the custom Canvas waveform emblem badge, and the always-on-top **`372×128` Mini-Player** (`src/ui/mini_player.rs`) renders only cover artwork, track/artist metadata, `[♥]`, transport controls, mini `PixelWave`, and restore button; `"Seaow"` and `"Seaow Music"` never appear in the sidebar, top bar, content views, or Mini-Player. Text branding lives **exclusively** in `Settings -> About` alongside the dedicated `Check for updates` button.
   - Zero AI badges/widgets and zero user-facing API key inputs (Last.fm, Discord, etc.).
7. **Zero-Leak In-Process `libmpv` FFI & `--wid` Video Surface (`src/audio/mpv_ffi.rs`, `src/platform/window_modes.rs`)**:
   - Dynamically loads `libmpv-2.dll` (Windows) or `libmpv.so.2` / `libmpv.so` (Linux) in-process via `libloading`.
   - Hardcodes `config=no`, `vo=null` (default audio-only mode), and `ytdl=no` (`load-scripts=no`) before initialization so `libmpv` **never** spawns `yt-dlp` and **never** reads or creates `%APPDATA%\mpv` or `~/.config/mpv`.
   - `VideoSurfaceBinder` binds native window handles (`--wid` `u64` HWND / X11 Window ID) and switches cleanly between `vo=null` and `vo=gpu` when toggling `Song | Clip` or floating video mode without spawning an external video player.
   - Applies 10-band EQ and loudness normalization filter chains from `seaowcore::audio` and provides a deterministic simulated clock fallback when `libmpv` is absent in headless CI test runs.
8. **Pure-Rust OS Shell & Minisign Shadow Updater (`src/platform/`, `src/updater/mod.rs`)**:
   - **OS Media Transport (`media_transport.rs`)**: Bridges Windows SMTC and Linux MPRIS2 (`org.mpris.MediaPlayer2.SeaowMusic`, `DesktopEntry = "seaow-music"`) with sanitized track metadata and deterministic headless fallback in CI.
   - **Autostart & Close Policy (`autostart.rs`)**: Generates channel-isolated Windows `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` commands (properly quoted with optional `--minimized`) and Linux XDG `~/.config/autostart/seaow-music*.desktop` entries alongside `close_to_tray` window close interception.
   - **Discord Rich Presence (`discord_ipc.rs`)**: Connects directly in-process to `\\.\pipe\discord-ipc-0..9` (Windows) or `$XDG_RUNTIME_DIR/discord-ipc-0..9` (Unix) using 8-byte little-endian `[opcode: u32, len: u32]` framing, enforcing HTTPS-only image URLs and degrading silently when Discord is closed.
   - **Shadow Updater (`updater/mod.rs`)**: Verifies official Seaow Minisign signatures (`minisign-verify`) and SHA-256 digests before atomically staging native updates under `Seaow/<channel>/bin`—accepting only the native `SeaowMusic` binary and `libmpv` while strictly rejecting `deno` and `yt-dlp`.

---

## 4. Single-Banner Storage & Zero-Leak Confinement Matrix

All persistent and ephemeral Desktop files must reside inside the channel-isolated `Seaow/<channel>` hierarchy (`Music`, `Music PTB`, `Music Canary`) resolved by `seaowcore::library::paths`:

| Subsystem | Allowed `Seaow/<channel>` Location | Forbidden External Path / Process (Eliminated) |
| :--- | :--- | :--- |
| **User Settings & Auth** | `%APPDATA%\Seaow\<channel>\` / `~/.config/Seaow/<channel>/` (`0600` files, `0700` dirs) | `%APPDATA%\com.seaow.music` / `~/.config/com.seaow.music` |
| **Offline `.seao` v2 Vault** | `%LOCALAPPDATA%\Seaow\<channel>\offline\` / `~/.local/share/Seaow/<channel>/offline/` | Unencrypted temp files or OS Downloads leaks |
| **Shadow Updater Staging** | `%LOCALAPPDATA%\Seaow\<channel>\bin\` / `~/.local/share/Seaow/<channel>/bin/` (native binary + `libmpv` only) | Bundled or staged `deno`, `yt-dlp`, or `WebView2Loader.dll` |
| **Logs & Instance Lock** | `%LOCALAPPDATA%\Seaow\<channel>\logs\` & `instance.lock` inside `Seaow\<channel>\` | Global `/tmp` user-identifiable logs or root AppData files |
| **JS Challenge Solver** | In-memory `seaowcore::resolver::JsChallengeSolver` (`boa_engine`, zero disk cache) | `deno.exe` subprocess & `%LOCALAPPDATA%\deno` / `~/.cache/deno` |
| **Media Engine (`libmpv`)** | In-process FFI (`config=no`, `ytdl=no`, `vo=null` / `--wid` `vo=gpu`) | `%APPDATA%\mpv`, `~/.config/mpv`, or `yt-dlp` hook |
| **Transitional Shell Fallbacks** | WebView `data_directory` under `Seaow\<channel>\EBWebView` (`webview` on Linux); CLI fallback `DENO_DIR` under `Seaow\<channel>\native\deno_cache` & `yt-dlp --no-cache-dir --ignore-config` | `%LOCALAPPDATA%\com.seaow.music`, `%LOCALAPPDATA%\yt-dlp`, `~/.cache/yt-dlp` |

---

## 5. Phased Cutover Plan

### Stage 1 — Single-Banner Hardening & Native Foundation (Implemented)

1. **In-Process `seaowcore::resolver` (`core/src/resolver/`) & Zero `deno.exe` Spawning**:
   - Shipped the pure-Rust sandboxed `boa_engine` `JsChallengeSolver` and shared `WEB_REMIX` / `ANDROID_VR` format selector inside `seaowcore`, wired both into `seaowdesktop` (`src/catalog/mod.rs`) and as the Tier-1 pure-Rust in-process solver inside transitional `apps/desktop/shell/src/shared/native/` (spawning zero `deno.exe` processes even before WebView boot).
   - Confined all transitional `apps/desktop/shell/` paths under `Seaow/<channel>` (`EBWebView` / `webview` `.data_directory(...)`, `DENO_DIR`, `--no-cache-dir`, `libmpv` `config=no` / `ytdl=no`) and unified root `Cargo.toml` across `core`, `apps/desktop/shell`, and `apps/desktop/native`.
2. **Parallel `apps/desktop/native/` (`seaowdesktop`) Foundation**:
   - Shipped the standalone pure-Rust `iced` + `wgpu` + `libmpv` FFI Desktop crate implementing the v3 Sanctuary UI, Nocturne & Daylight tokens, luminance-aware WCAG AA cover contrast, `PixelWave` scrubber, 2-tab `Lyrics | Queue` invariant, single-banner `Seaow/Music` storage, and `"Seaow Music"` Windows PE identity.

### Stage 2 — OS Integration & Real-Time Network Parity (Implemented)

1. **Shared Real-Time & Session Security in `seaowcore` (`core/src/connect/`, `core/src/sync/`)**:
   - Implemented pure-Rust **Listen Together E2E** (`together_e2e.rs`: `AES-256-GCM` with room-bound AAD, `HKDF-SHA256` high-entropy keys, `210,000`-iteration `PBKDF2-HMAC-SHA256` room-code derivation, and monotonic anti-replay `seq`), **Seaow Connect** wire frames and `ConnectSessionState` (`protocol.rs`), and atomic **`AccountSessionGuard`** (`account_guard.rs`) protecting `.seao` offline vaults across session refreshes vs account switches.
2. **OS Shell, `372×128` Mini-Player, `--wid` Video Surface & Minisign Shadow Updater (`apps/desktop/native/`)**:
   - Implemented Windows SMTC & Linux MPRIS2 transport (`src/platform/media_transport.rs`), single-banner `--minimized` autostart and `close_to_tray` (`src/platform/autostart.rs`), pure-Rust binary-framed Discord Rich Presence IPC (`src/platform/discord_ipc.rs`), always-on-top `372×128` Mini-Player (`src/ui/mini_player.rs`), `VideoSurfaceBinder` `--wid` `libmpv` surface binding (`src/platform/window_modes.rs`), and the Minisign + SHA-256 Shadow Updater (`src/updater/mod.rs`) confined to `Seaow/<channel>/bin` with zero `deno`/`yt-dlp`.

### Stage 3 — Native Packaging Pipeline & WebView2 Retirement (Implemented Pipeline, Cutover Ready)

1. **Dedicated Native Desktop Packagers & Hermetic Tests (`tools/desktop/`)**:
   - Shipped `tools/desktop/build_native_linux.sh`, `tools/desktop/build_native_windows.ps1`, and `tools/desktop/tests/native_packaging.test.mjs` producing zero-WebView2, zero-WebKit2GTK, zero-Deno, and zero-`yt-dlp` deliverables under `out_native/<channel>/` while keeping transitional `build_linux.sh` / `build_app.ps1` intact during final release validation.
2. **Zero-Friction User Profile Continuity & Transitional Shell Retirement**:
   - Because `seaowdesktop` reads and writes the exact same `Seaow/<channel>` config, `identity.json`, library state, and `.seao` v2 encrypted offline vaults, existing `v1.x` users upgrade seamlessly without re-authenticating or re-downloading offline tracks; once all channels switch to `out_native/<channel>/` and Native Android runs on Jetpack Compose + Media3 + `seaowcore` (`UniFFI`), `apps/desktop/shell/` and external `deno` / `yt-dlp` scripts are retired.

---

## 6. Stage 3 Native Packaging Pipeline

All native packaging scripts keep tracked source manifests (`Cargo.toml`) 100% immutable and emit channel-isolated artifacts (`ptb`, `canary`, `release`):

1. **Linux Native Packager (`tools/desktop/build_native_linux.sh`)**:
   - Invocation: `tools/desktop/build_native_linux.sh --channel ptb|canary|release --no-bump` (defaults to `ptb`).
   - Compiles `cargo build --release -p seaowdesktop --bin seaowmusic` and writes deliverables to `apps/desktop/assets/linux/out_native/<channel>/`:
     - `seaow-music-native-linux-x86_64`: standalone native x86_64 executable (`0755`).
     - `SeaowMusicNative_latest_x86_64.deb`: deterministic root-owned Debian package (`dpkg-deb --root-owner-group`) installing `/usr/bin/<binary>` (`seaow-music`, `seaow-music-ptb`, or `seaow-music-canary`), `/usr/share/applications/<desktop_id>.desktop` (`com.seaow.music*.desktop`), `hicolor` PNG icons (`32x32` through `512x512`) from `apps/desktop/shell/icons/`, and `Depends: libmpv2 | libmpv1, libc6` (**strictly zero `libwebkit2gtk-4.1-0`, zero `deno`, zero `yt-dlp`**).
     - `SHA256SUMS`: SHA-256 digest manifest (including `.sig` files when signed with an out-of-tree `SEAOW_MINISIGN_KEY`).
2. **Windows Native Packager (`tools/desktop/build_native_windows.ps1`)**:
   - Invocation: `powershell -ExecutionPolicy Bypass -File tools/desktop/build_native_windows.ps1 -Channel ptb|canary|release -NoBump` (defaults to `ptb`).
   - Compiles `cargo build --release -p seaowdesktop --bin seaowmusic`, verifies `libmpv-2.dll` presence, explicitly refuses and excludes `WebView2Loader.dll`, `MicrosoftEdgeWebview2Setup.exe`, `deno.exe`, and `yt-dlp.exe`, stages `SeaowMusic.exe` (`SeaowMusic-PTB.exe` / `SeaowMusic-Canary.exe`) + `libmpv-2.dll` under `apps/desktop/assets/windows/out_native/<channel>/`, optionally signs with an out-of-tree `SEAOW_MINISIGN_KEY`, and writes `SHA256SUMS`.
3. **Automated Hermetic Packaging Verification (`tools/desktop/tests/native_packaging.test.mjs`)**:
   - Executes `build_native_linux.sh` inside a disposable temporary checkout across `ptb`, `canary`, and `release` with forbidden network/privilege commands (`curl`, `wget`, `sudo`, `apt-get`, `pnpm`, `tauri` blocked), inspects `.deb` control metadata and payloads via `dpkg-deb`, verifies `Cargo.toml` immutability, rejects in-repository signing keys and malformed arguments, and audits static zero-WebView2 / zero-Deno / zero-`yt-dlp` invariants on `build_native_windows.ps1`.

---

## 7. Verification Suite

Run Rust builds sequentially (or with isolated `CARGO_TARGET_DIR` paths) so build artifacts never contend:

```bash
# 1. Unified Rust workspace (seaowcore + seaowdesktop + transitional shell)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Stage 3 native zero-WebView2 / zero-Deno / zero-yt-dlp packaging tests
bash -n tools/desktop/build_native_linux.sh
node --test tools/desktop/tests/native_packaging.test.mjs

# 3. Transitional Linux packaging regression test
node --test apps/desktop/web/tests/linuxPackaging.test.mjs
```
