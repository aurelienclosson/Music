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
    UI["apps/desktop/native (seaowdesktop)<br/>iced 0.13 + wgpu + Inter + Nocturne/Daylight"]
    MPV["In-Process libmpv FFI (libloading)<br/>libmpv-2.dll / libmpv.so.2 (config=no, ytdl=no)"]
    CORE["core/ (seaowcore)<br/>Pure-Rust Shared Domain Core"]
    BOA["seaowcore::resolver<br/>In-Process boa_engine JS Solver + WEB_REMIX/ANDROID_VR"]
    SEAO["seaowcore::offline & library<br/>.seao v2 ChaCha20-Poly1305 + Seaow/Music (0600/0700)"]
    ANDROID["apps/android (Jetpack Compose + Media3)<br/>Shared via seaowcore::ffi (UniFFI)"]

    UI --> CORE
    UI --> MPV
    CORE --> BOA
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
- **`connect/`**: Seaow Connect session state, device identity, and remote playback handoff domain contracts.
- **`sync/`**: Account session helpers and Last.fm scrobbling signature & parameter allowlists (`lastfm.rs`).
- **`ffi/`**: `UniFFI` interface (`seaowcore_bindgen`) exposing `seaowcore` directly to Native Android (Kotlin + Jetpack Compose + Media3) and future iOS targets.

### 2.2 Native Single-Process Desktop Application (`apps/desktop/native/`, crate `seaowdesktop`)

`seaowdesktop` produces the native `seaowmusic` (`SeaowMusic.exe`) executable using pure Rust (`iced` `0.13`, `wgpu`, `tiny-skia`, `tokio`, `libloading`):

```text
apps/desktop/native/
├── Cargo.toml                  # Package seaowdesktop, binary seaowmusic
├── build.rs                    # Windows PE metadata ("Seaow Music") & icon embedding
└── src/
    ├── main.rs                 # Entry point, Seaow/Music single-instance lock & logs/
    ├── storage/
    │   └── mod.rs              # Single-banner Seaow/<channel> config/data & atomic JSON store
    ├── theme/
    │   ├── mod.rs              # Theme selection (System / Daylight / Nocturne)
    │   ├── tokens.rs           # Exact colour & surface parity with tokens.css
    │   └── contrast.rs         # WCAG 2.1 relative luminance & adaptive cover stage palette
    ├── audio/
    │   ├── mod.rs              # Playback controller, 10-band EQ & loudness filter chain
    │   └── mpv_ffi.rs          # Dynamic libmpv loader enforcing config=no, vo=null, ytdl=no
    ├── state/
    │   ├── mod.rs              # Root reactive application state & async command routing
    │   ├── navigation.rs       # View router, history stack, Ctrl+K global search
    │   ├── player.rs           # Transport, queue, synced lyrics, 2-tab Lyrics | Queue state
    │   └── library.rs          # Playlists, likes, offline .seao index, Connect hostname
    └── ui/
        ├── mod.rs              # Root layout shell & keyboard shortcut dispatch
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
   - Fullscreen Sanctuary renders an overscanned, continuously animated multi-stop Living Cover Canvas behind a centered `Track | Clip` top mode pill—eliminating framed square album boxes, cropped portrait subjects, and hard geometric seams.
4. **120 Hz Sinusoidal `PixelWave` Scrubber (`src/ui/player_bar.rs`)**:
   - GPU Canvas-rendered sinusoidal progress wave driven smoothly at display refresh rate while playing, paired with an inline crimson volume slider, `[♥] [≣+/≣✓]` actions, `Lyrics` and `Queue` toggles, and the `● <Hostname>` Connect output badge populated from the real OS hostname.
5. **Desktop 2-Tab `Lyrics | Queue` Rule**:
   - Both the `340px` docked right side panel and the fullscreen Sanctuary bottom capsule expose **strictly 2 tabs: `Lyrics` and `Queue`**. Mobile-only `Focus` mode and `Sleep Timer` never appear on Desktop.
6. **Zero Brand Text in Main Chrome & Zero AI / API Key UI**:
   - The sidebar renders only the custom Canvas waveform emblem badge; `"Seaow"` and `"Seaow Music"` never appear in the sidebar, top bar, or content views. Text branding lives **exclusively** in `Settings -> About` alongside the dedicated `Check for updates` button.
   - Zero AI badges/widgets and zero user-facing API key inputs (Last.fm, Discord, etc.).
7. **Zero-Leak In-Process `libmpv` FFI (`src/audio/mpv_ffi.rs`)**:
   - Dynamically loads `libmpv-2.dll` (Windows) or `libmpv.so.2` / `libmpv.so` (Linux) in-process via `libloading`.
   - Hardcodes `config=no`, `vo=null` (audio-only mode), and `ytdl=no` (`load-scripts=no`) before initialization so `libmpv` **never** spawns `yt-dlp` and **never** reads or creates `%APPDATA%\mpv` or `~/.config/mpv`.
   - Applies 10-band EQ and loudness normalization filter chains from `seaowcore::audio` and provides a deterministic simulated clock fallback when `libmpv` is absent in headless CI test runs.

---

## 4. Single-Banner Storage & Zero-Leak Confinement Matrix

All persistent and ephemeral Desktop files must reside inside the channel-isolated `Seaow/<channel>` hierarchy (`Music`, `Music PTB`, `Music Canary`) resolved by `seaowcore::library::paths`:

| Subsystem | Allowed `Seaow/<channel>` Location | Forbidden External Path / Process (Eliminated) |
| :--- | :--- | :--- |
| **User Settings & Auth** | `%APPDATA%\Seaow\<channel>\` / `~/.config/Seaow/<channel>/` (`0600` files, `0700` dirs) | `%APPDATA%\com.seaow.music` / `~/.config/com.seaow.music` |
| **Offline `.seao` v2 Vault** | `%LOCALAPPDATA%\Seaow\<channel>\offline\` / `~/.local/share/Seaow/<channel>/offline/` | Unencrypted temp files or OS Downloads leaks |
| **Logs & Instance Lock** | `%LOCALAPPDATA%\Seaow\<channel>\logs\` & lockfile inside `Seaow\<channel>\` | Global `/tmp` user-identifiable logs or root AppData files |
| **JS Challenge Solver** | In-memory `seaowcore::resolver::JsChallengeSolver` (`boa_engine`, zero disk cache) | `deno.exe` subprocess & `%LOCALAPPDATA%\deno` / `~/.cache/deno` |
| **Media Engine (`libmpv`)** | In-process FFI (`config=no`, `ytdl=no`) | `%APPDATA%\mpv`, `~/.config/mpv`, or `yt-dlp` hook |
| **Transitional Shell Fallbacks** | WebView `data_directory` under `Seaow\<channel>\EBWebView` (`webview` on Linux); CLI fallback `DENO_DIR` under `Seaow\<channel>\native\deno_cache` & `yt-dlp --no-cache-dir --ignore-config` | `%LOCALAPPDATA%\com.seaow.music`, `%LOCALAPPDATA%\yt-dlp`, `~/.cache/yt-dlp` |

---

## 5. Phased Cutover Plan

### Stage 1 — Immediate Single-Banner Hardening & Native Foundation

1. **Zero `deno.exe` Runtime Spawning in Transitional Shell (`apps/desktop/shell/`)**:
   - Prioritize the in-app serialized WebWorker JS solver whenever `app_handle()` is available so Desktop playback spawns zero `deno.exe` child processes.
   - Confine headless/test fallback `deno` invocations with `DENO_DIR=<Seaow/channel>/native/deno_cache` and `NO_UPDATE_CHECK=1`.
   - Enforce `--no-cache-dir` and `--ignore-config` on fallback `yt-dlp` arguments, `config=no` / `ytdl=no` on `libmpv`, and explicit `.data_directory(...)` under `Seaow/<channel>/EBWebView` (Windows) / `Seaow/<channel>/webview` (Linux) across every secondary WebView window.
2. **In-Process `seaowcore::resolver` (`core/src/resolver/`)**:
   - Ship the pure-Rust sandboxed `boa_engine` `JsChallengeSolver` and shared `WEB_REMIX` / `ANDROID_VR` format selector inside `seaowcore`.
3. **Parallel `apps/desktop/native/` (`seaowdesktop`) Foundation**:
   - Ship the standalone pure-Rust `iced` + `wgpu` + `libmpv` FFI Desktop crate implementing the v3 Sanctuary UI, Nocturne & Daylight tokens, luminance-aware WCAG AA cover contrast, `PixelWave` scrubber, 2-tab `Lyrics | Queue` invariant, single-banner `Seaow/Music` storage, and `"Seaow Music"` Windows PE identity.

### Stage 2 — OS Integration & Real-Time Network Parity

1. **OS Media Transport & Shell Integration**:
   - Wire `souvlaki` directly into `seaowdesktop` for Windows SMTC (hardware media keys, volume flyout, lockscreen artwork) and Linux MPRIS2 D-Bus (`org.mpris.MediaPlayer2.SeaowMusic` for GNOME, KDE, and Waybar).
   - Add native system tray (`closeToTray`), `--minimized` autostart (`HKCU\...\Run` and XDG `~/.config/autostart`), custom frameless Windows Aero Snap / Wayland-X11 edge resize hit-testing, Discord Rich Presence, and the always-on-top native Mini-Player (`372×128`).
2. **Hardware-Accelerated Video Clip Stage**:
   - Embed `libmpv` video rendering via native window/surface handles (`--wid` / OpenGL-Vulkan render context) for the Sanctuary `Track | Clip` switch and detached floating video stage.
3. **Native Auth, Connect, Listen Together & Shadow Updater**:
   - Implement native OAuth / YouTube Music cookie bootstrap preserving atomic in-memory `account_menu` verification before writing `identity.json` or rotating `.seao` offline keys.
   - Connect pure-Rust WebSocket clients to **Seaow Connect** (`wss://api.seaow.com`) and **Listen Together E2E** (`wss://together.seaow.com`, `AES-256-GCM` with room-bound AAD and monotonic `seq`).
   - Port the Minisign-verified Shadow Updater (`https://{cdn,music}.seaow.com/updates/<channel>/latest.json`) directly into `seaowdesktop` for atomic binary updates under `Seaow/<channel>/bin`.

### Stage 3 — Packaging Cutover & WebView2 Retirement

1. **Installer & Package Switch**:
   - Re-target Windows NSIS (`apps/desktop/assets/windows/installer.nsi` → `SeaowMusic-Setup.exe`) and Linux packagers (`.deb`, `.rpm`, `.AppImage`, Arch `PKGBUILD`, `install.sh`) to package `seaowdesktop` (`SeaowMusic.exe` / `seaowmusic` + `libmpv`), removing the Microsoft Edge WebView2 bootstrapper and `webkit2gtk-4.1` runtime dependency.
2. **Zero-Friction User Profile Continuity**:
   - Because `seaowdesktop` reads and writes the exact same `Seaow/<channel>` config, `identity.json`, SQLite/JSON library state, and `.seao` v2 encrypted offline vaults, existing users upgrade from `v1.x` via the signed updater without re-authenticating or re-downloading offline tracks.
3. **Retirement of `apps/desktop/shell/`**:
   - Once Desktop installers run on `seaowdesktop` and Android runs natively on Jetpack Compose + Media3 + `seaowcore` (`UniFFI`), retire the transitional Tauri/WebView host `apps/desktop/shell/` and remove external `deno` / `yt-dlp` binary bundling scripts.

---

## 6. Verification Suite

Run builds sequentially (or with isolated `CARGO_TARGET_DIR` paths) so Rust artifacts never collide:

```bash
# 1. Shared pure-Rust core (including in-process boa_engine resolver)
CARGO_TARGET_DIR=/tmp/target_coresolver cargo clippy --manifest-path core/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/target_coresolver cargo test --manifest-path core/Cargo.toml

# 2. Tier B single-process native Desktop application (iced + wgpu + libmpv FFI)
CARGO_TARGET_DIR=/tmp/target_desktopnative cargo clippy --manifest-path apps/desktop/native/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/target_desktopnative cargo test --manifest-path apps/desktop/native/Cargo.toml

# 3. Transitional Desktop shell single-banner confinement checks
CARGO_TARGET_DIR=/tmp/target_shellcleanup cargo clippy --manifest-path apps/desktop/shell/Cargo.toml --all-targets -- -D warnings
CARGO_TARGET_DIR=/tmp/target_shellcleanup cargo test --manifest-path apps/desktop/shell/Cargo.toml
```
