# Seaow Music Pure-Rust Native Desktop Specification (Nightly Overhaul)

Production engineering specification for the **Single-Process / Single-Banner Pure-Rust Native Desktop Architecture** of **Seaow Music** on Windows and Linux (`apps/desktop/native/` + `core/`). Read [CONTRIBUTING.md](../CONTRIBUTING.md), [docs/architecture.md](./architecture.md), and [docs/desktop.md](./desktop.md) alongside this specification.

---

## 1. Single-Banner Philosophy

Seaow Music Desktop (`v2.3.0`) enforces a strict **Single-Banner Invariant**:

> **One OS process (`Seaow Music`), one storage hierarchy (`Seaow/Music`), zero browser runtimes, zero external helper processes, and zero scattered `%APPDATA%` / `%LOCALAPPDATA%` or XDG directories.**

### Why Seaow Music Eliminated Multi-Process WebView & CLI Helpers

| Dimension | Legacy Multi-Process Stack (`apps/desktop/shell/` + WebView2) | v2.3.0 Production Native Desktop (`apps/desktop/native/`) |
| :--- | :--- | :--- |
| **OS Processes** | Host binary + `msedgewebview2.exe` (×5 Chromium processes) + `Crashpad` + `deno.exe` + fallback `yt-dlp.exe` | **1 single native process**: `Seaow Music` (`seaow-music.exe` / `seaow-music-linux-x86_64`) |
| **Steady-State RAM** | ~510+ MB combined (`msedgewebview2.exe` + `Crashpad` ~474 MB, `deno.exe` ~36 MB, plus host) | **Ultra-low memory**: strict **12 MiB** `ArtworkCache` byte-budget LRU (`<= 48` entries, `<= 4` sharp `544px` covers), `WGPU_POWER_PREFERENCE=low`, and zero `libmpv` heap |
| **UI Rendering** | DOM/CSS inside Chromium WebView2 (Windows) or WebKit2GTK (Linux) | Pure-Rust **`iced 0.13` + `wgpu`** (`WGPU_POWER_PREFERENCE=low` + `tiny-skia` software fallback) |
| **YouTube JS Challenges** | WebWorker solver or external `deno.exe` subprocess | In-process **`oxc_parser` AST + persistent QuickJS-NG (`rquickjs`)** (**~185 ms cold**, **< 5 ms warm**, `60 s` idle TTL reclaim) |
| **Audio / Demux Engine** | Dynamic `libmpv` + external `yt-dlp` CLI fallback | **100% Pure-Rust `Symphonia 0.6.1` + `symphonia-opus 0.1.3` + `CPAL 0.18.2`** (ALSA / WASAPI, 10-band RBJ biquad EQ, adaptive loudness normalizer, soft true-peak limiter, Catmull-Rom resampler, 2 MiB HTTP range LRU, RAM-only `.seao` v2 `SeaoMediaSource`, dual-deck equal-power crossfade, headless `SimulatedDeck`) |
| **Personalization** | Static shuffle / remote feed order only | On-device **`TasteEngine`** (< 1 ms, daypart `ListeningContext::new(local_hour)`, Anti-15-Skips pivot, Markov transitions, search re-ranking, immediate Fisher-Yates shuffle & exact unshuffle) |
| **Filesystem Footprint** | Risk of external folders (`com.seaow.music`, `deno`, `yt-dlp`, `mpv`) | **100% confined** under `Seaow/Music` (single-install identity with in-settings `Production | Beta | Nightly` channel switcher & channel-specific icons) |
| **Installer Dependency** | Requires Microsoft Edge WebView2 Runtime (`webkit2gtk-4.1` on Linux) + `libmpv` | **Zero libmpv / WebView2 / WebKit2GTK / Deno / yt-dlp** — single self-contained binary (`Depends: libasound2t64 \| libasound2, libc6` on Linux; 2-file NSIS setup on Windows) |

### Process & Task Manager Identity

- **Single Branded Process**: On Windows, `apps/desktop/native/build.rs` embeds Win32 PE version resources (`ProductName = "Seaow Music"`, `FileDescription = "Seaow Music"`, `CompanyName = "Seaow"`, `LegalCopyright = "Copyright © 2026 Seaow"`) with `icon.ico` and `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
- **Clean OS Presence**: Windows Task Manager and Linux process monitors display **one** `"Seaow Music"` entry — never `"Microsoft Edge WebView2"`, `"Deno"`, or `"yt-dlp"`.

---

## 2. Crate & Module Architecture

```mermaid
flowchart TD
    UI["apps/desktop/native (seaowdesktop)<br/>iced 0.13 + wgpu + Google Sans TTFs + 2x Lanczos3 SDF Rounded Artwork + 372x128 Mini-Player"]
    OS["seaowdesktop::platform & updater<br/>Win11 DWM + SMTC/MPRIS + Wakeup IPC + Optional Tray + Discord IPC + Streaming Updater"]
    AUDIO["Pure-Rust Audio Engine (core::desktop::audio_symphonia)<br/>symphonia 0.6.1 + symphonia-opus 0.1.3 + cpal 0.18.2 (ALSA/WASAPI, 10-band EQ, 2 MiB HTTP LRU, RAM seao://)"]
    CORE["core/ (engine :: SeaowRuntime)<br/>Unified Pure-Rust Shared Domain Core"]
    SOLVER["engine::resolver<br/>oxc_parser + Tree-Shaker + Persistent QuickJS-NG (185 ms) + FLAC/ALAC"]
    TASTE["engine::taste<br/>On-Device TasteEngine (Daypart ListeningContext + Anti-15-Skips + Markov + Search Rerank)"]
    NET["engine::auth, ytm, connect & sync<br/>InnerTube HTTP + v1.0.x Migration + Connect/TogetherRoomSession + Last.fm MobileSession"]
    SEAO["engine::offline & library<br/>.seao v2 ChaCha20-Poly1305 OfflineManager + Seaow/Music (0600/0700)"]
    ANDROID["apps/android (Jetpack Compose M3 + Media3)<br/>12 MiB Coil 3 LRU + Fisher-Yates Shuffle + Channel Switcher + UniFFI (libengine.so)"]

    UI --> OS
    UI --> CORE
    UI --> AUDIO
    OS --> CORE
    CORE --> SOLVER
    CORE --> TASTE
    CORE --> NET
    CORE --> SEAO
    ANDROID -. "UniFFI (FfiSeaowRuntime)" .-> CORE
```

### 2.1 Shared Pure-Rust Domain Core (`core/`, crate `engine`)

`engine` contains zero Tauri, WebView, or UI framework dependencies and powers both `seaowdesktop` and native Android (`libengine.so` via UniFFI):

- **`resolver/`** (default feature `js_solver`):
  - **185 ms `oxc_parser` + Persistent QuickJS-NG (`rquickjs`) Solver**: Parses YouTube `base.js` natively in Rust with `oxc_parser`, extracts solver symbols with zero JS codegen, tree-shakes only transitive dependencies by slicing original source bytes, and evaluates inside persistent warm QuickJS-NG worker realms (LRU=4, 64 MiB memory, 2 MiB stack, 2 s interrupt deadline, frozen `location`). Achieves **~185 ms cold** and **< 5 ms warm** with zero disk/network/process side effects.
  - **Automatic Stereo FLAC/ALAC Lossless Selection & Failover**: `best_audio` automatically selects the highest-bitrate stereo non-DRM stream on `Quality::High` (excluding DRM and multichannel surround codecs `ec-3`, `ac-3`, `dtse`, `dtsx`, `iamf`) while respecting `Normal`/`Low` bitrate ceilings. `InnerTubeStreamResolver` manages `WEB_REMIX` ↔ `ANDROID_VR` failover and 8 s watch-history `playback_ping_url` verification.
- **`taste/` (`TasteEngine`)**:
  - Learns strictly on-device from implicit signals (`Completed`, `Replayed`, `Liked`, `ManualSearchPick`, `FastSkip`, `LateSkip`) in `< 1 ms` using daypart-only `ListeningContext::new(local_hour: u8)`, persisted atomically in `Seaow/Music/taste.json` (`0600`, backward-compatible `#[serde(default)]` deserialization, LRU-capped at 2,000 tracks / 2,000 artists / 16 outgoing Markov edges per track) and wiped cleanly on `AccountSwitched`, `SignedOut`, or `SeaowRuntime::reset_taste_profile` / UniFFI `taste_reset`.
  - **Anti-15-Skips Session Pivot & Personalized Shelf**: Activates Session Pivot Mode after 2 consecutive fast skips (`< 12 s` or `< 15%`), re-ranks search results non-destructively, and builds the personalized `"For You"` (`"Pour vous"`) Home shelf once `>= 3` signals are recorded.
- **`auth/`, `catalog/`, `ytm/`, `offline/`, `connect/`, `sync/`, `library/`, `runtime.rs`, `ffi/`**:
  - `SeaowRuntime::open(local_dir, config_dir)` wires `AuthStore` (`v1.0.x` `identity.json`/`master.key` migration), `YtmClient` (authoritative `has_video_clip` detection, localized zero-jargon errors, 4-tier + LRCLIB synced lyrics), `InnerTubeStreamResolver`, `OfflineManager` (`.seao` v2 AEAD chunks), `TasteEngine`, `ConnectClient` + `TogetherRoomSession` (`AES-256-GCM`, checksummed `XXXX-XXXXX` invite codes via `generate_together_short_code` / `derive_together_short_code`, `TogetherMessagePayload::{Transport, Seek, Track, Queue}` sync), and `LastFmHttpClient` (`lastfm_authenticate`, `lastfm_disconnect`, `lastfm_connected_username`).
  - `ffi/` exposes stateful `FfiSeaowRuntime` directly to Kotlin (`apps/android/`).

### 2.2 Production Native Single-Process Desktop Application (`apps/desktop/native/`)

```text
apps/desktop/native/
├── Cargo.toml                  # Package seaowdesktop (packaged as seaow-music.exe / seaow-music-linux-x86_64)
├── build.rs                    # Windows PE metadata ("Seaow Music"), PerMonitorV2 manifest & icon.ico
├── assets/fonts/               # Embedded static Google Sans OFL TTFs (Regular/Medium/SemiBold/Bold) + OFL.txt
└── src/
    ├── main.rs                 # Shadow trampoline, SingleInstanceGuard (instance.lock + wakeup.signal), close_to_tray=false default
    ├── storage/mod.rs          # Single-banner Seaow/<channel> config/data/temp confinement & atomic JSON store
    ├── catalog/mod.rs          # Arc<SeaowRuntime> facade (zero mock fixtures)
    ├── network/                # Connect & unified TogetherRoomSession + Last.fm persistence + live WS subscriptions (live_ws.rs)
    ├── theme/                  # Espresso Dark (#161210/#F2B880) & Crema Light (#FFF8F4/#784922) tokens.rs & WCAG 2.1 contrast.rs
    ├── audio/                  # Dynamic libmpv FFI (vo=null, config=no, ytdl=no, volume-ramp crossfade) + in-RAM seao:// (seao_stream.rs)
    ├── platform/               # Win11 DWM corners, HWND SMTC/wakeup restore, MPRIS2, optional real tray, off-UI Discord IPC, 372x128 Mini-Player
    ├── updater/                # Streaming background Minisign + SHA-256 updater (10s/15s/300s timeouts, lock-safe restart, trampoline.rs)
    ├── state/                  # AppState, actions, catalog_reducers, library, player, navigation, os_runtime
    └── ui/                     # artwork.rs (2x Lanczos3 SDF rounded images + 256x256 f32+IGN aura + 2D-feathered 75% stage),
                                # onboarding.rs (1-click Google Sign-In + Connect QR/code pairing), hover-only card Play buttons,
                                # sortable track table, multi-column Library grids, anchored popovers, borderless Sanctuary lyrics,
                                # player_bar, mini_player, settings, zero-jargon i18n_{fr,en}.rs
```

---

## 3. Native UI, Typography, Lifecycle & Audio Invariants

1. **Espresso Dark & Crema Light Material 3 Expressive Parity (`src/theme/tokens.rs`)**: Exact token parity (**Espresso Dark** `#161210` / `#F2B880`, **Crema Light** `#FFF8F4` / `#784922`), embedded static `Google Sans` (`400/500/600/700`) TTFs, `CircleShape` pills, and **100% round Play/Pause buttons**.
2. **`2×` HiDPI Lanczos3 Analytical-SDF Rounded Image Pipeline & `256×256` Dithered Sanctuary Stage (`src/ui/artwork.rs`, `src/ui/glow.rs`, `src/theme/contrast.rs`)**: Because `iced 0.13` clips containers with rectangular scissors, covers and banners are downsampled via `2×` Lanczos3 with analytical-SDF alpha masks (`card 16px`, `thumb 8..11px`, `circle 50%`, `28px` Hero & `24px` Explore inverse corner masks). Fullscreen Sanctuary renders a `256×256` `f32`-blurred + IGN-dithered ambient aura beneath a 2D-feathered `75%`-height cover stage and localized bottom-left WCAG AA scrim.
3. **`60Hz` Visible-Only Motion & Pure Audio 2-Tab `Lyrics | Queue` Sanctuary**: `250ms` background command/wakeup polling is decoupled from `60Hz` visible-only animation ticks (`PixelWave` scrubber). Desktop exposes **strictly 2 player tabs (`Lyrics` and `Queue`)** — zero video/clip toggle, zero `Focus` mode, and zero `Sleep Timer` — with centered auto-scrolling borderless lyrics (`• • •` instrumental dots, hidden scrollbars).
4. **Brand Restraint & Strict Consumer Zero-Jargon UX Policy**: `"Seaow"` / `"Seaow Music"` appears exclusively in `Settings -> About`. Zero `.seao v2`, `ChaCha20`, `AES-256-GCM`, `Minisign`, `-14 LUFS`, `lavfi`, `rquickjs`, internal codenames, raw filesystem paths, or `System` diagnostic cards appear anywhere in user-facing UI (`Français / English` selector, Last.fm login, discreet `"Reset my recommendations"` in Account, 2-step offline purge confirmation).
5. **In-RAM `.seao` v2 `libmpv` Protocol & Volume-Ramp Crossfade (`src/audio/seao_stream.rs`, `src/audio/mpv_ffi.rs`)**: Custom `mpv_stream_cb_add_ro` (`seao://<track_id>`) decrypts 64 KiB `ChaCha20-Poly1305` chunks strictly in RAM with zeroization on drop (`vo=null`, `config=no`, `ytdl=no`, `load-scripts=no`).
6. **Zero-WebView2 1-Click Onboarding (`src/ui/onboarding.rs`)**: Provides 1-click Google Sign-In and Seaow Connect QR / 6-character phone pairing with zero manual cookie/`authuser` import form.
7. **Close Policy, Single-Instance Wakeup & Streaming Background Self-Updater (`src/main.rs`, `src/updater/`)**: `close_to_tray` defaults to `false` (`✕` quits cleanly; optional real native system tray icon when enabled). Relaunching the shortcut signals `Seaow/<channel>/wakeup.signal` to restore and focus the running window. The background updater uses `10s` connect / `15s` manifest / `300s` streaming download timeouts, stages silently `3s` after launch, presents a 1-click `"Update and restart"` pill (with explicit retry CTA on error), drops `SingleInstanceGuard` **before** spawning the replacement binary, retries lock acquisition up to `8s` in `trampoline.rs`, and applies `.old.<pid>` rename fallback on Windows.

---

## 4. Single-Banner Storage & Zero-Leak Confinement Matrix

| Subsystem | Allowed `Seaow/<channel>` Location | Eliminated External Path / Process |
| :--- | :--- | :--- |
| **User Settings & Auth** | `%APPDATA%\Seaow\<channel>\` / `~/.config/Seaow/<channel>/` (`0600`/`0700`) | `%APPDATA%\com.seaow.music` / `~/.config/com.seaow.music` |
| **Offline `.seao` v2 Vault** | `%LOCALAPPDATA%\Seaow\<channel>\offline\` / `~/.local/share/Seaow/<channel>/offline/` | Plaintext temp files or localhost HTTP exposure |
| **On-Device Taste Profile** | `%LOCALAPPDATA%\Seaow\<channel>\taste.json` (`0600`, wiped on sign-out) | Remote telemetry or third-party AI APIs |
| **Shadow Updater Staging** | `%LOCALAPPDATA%\Seaow\<channel>\bin\seaow-music.exe` / `~/.local/share/Seaow/<channel>/bin/` | Legacy `SeaowMusic.exe`, `deno.exe`, `yt-dlp.exe`, `WebView2Loader.dll` |
| **Logs, Covers, Lock & Temp** | `%LOCALAPPDATA%\Seaow\<channel>\{logs,cache/covers,instance.lock,wakeup.signal}` | Global `/tmp` / `%TEMP%` escapes or root AppData files |
| **JS Challenge Solver** | In-memory `oxc_parser` + QuickJS-NG (`rquickjs`, zero disk cache) | `deno.exe` subprocess & `%LOCALAPPDATA%\deno` |
| **Media Engine (`libmpv`)** | In-process FFI (`vo=null`, `config=no`, `ytdl=no`, `seao://`) | `%APPDATA%\mpv`, `~/.config/mpv`, or `yt-dlp` hook |

---

## 5. Production Packaging Pipeline (v2.3.0)

All native packaging scripts keep tracked source manifests (`Cargo.toml`) immutable and refuse forbidden legacy artifacts:

1. **Linux Native Packager (`tools/desktop/build_native_linux.sh`)**:
   - Builds **`seaow-music-native-linux-x86_64`** and deterministic root-owned **`SeaowMusicNative_latest_x86_64.deb`** (`Depends: libasound2t64 | libasound2, libc6`, unified single-install `seaow-music` / `com.seaow.music` with per-channel icons for `release`, `beta`, `nightly`, **zero `libmpv`**, **zero `webkit2gtk`**) + `SHA256SUMS` under `apps/desktop/assets/linux/out_native/<channel>/`.
2. **Linux-Host Windows NSIS Installer Builder (`tools/desktop/build_native_windows_nsis.sh` + `tools/desktop/native_installer.nsi`)**:
   - Builds `SeaowMusic_<ver>_x64-setup.exe` via `makensis` (French + English MUI2, `$LOCALAPPDATA\Programs\Seaow Music`, cleaning up legacy `libmpv-2.dll`, and installing strictly 2 files: `seaow-music.exe` and channel-specific `icons/icon.ico`).
3. **Windows-Host Native Packager (`tools/desktop/build_native_windows.ps1`)**:
   - Stages a single self-contained `SeaowMusic.exe` + `SHA256SUMS` across `release`, `beta`, and `nightly`, strictly refusing `libmpv-2.dll`, `mpv-2.dll`, `WebView2Loader.dll`, `deno.exe`, and `yt-dlp.exe`.
4. **Automated Hermetic Packaging Verification (`tools/desktop/tests/native_packaging.test.mjs`)**:
   - Validates Linux `.deb` generation across `release`/`beta`/`nightly` (ALSA-only `Depends` + exact per-channel icons), Windows PowerShell static invariants, and Linux-host 2-file NSIS compilation + forbidden-artifact refusal.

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
