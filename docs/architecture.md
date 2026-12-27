# Seaow Music Architecture & Invariants (v2.4.0 Unified Flutter Material Design 3)

Technical reference for **Seaow Music** (`https://github.com/aurelienclosson/Music`), shipping the **v2.4.0 Unified Flutter Material Design 3** architecture across **Android Mobile** and **Windows & Linux Desktop**, backed by the shared pure-Rust domain core `core/` (`engine`). Read [CONTRIBUTING.md](../CONTRIBUTING.md) first for governance, naming rules, and LLM calibration; see [docs/desktop.md](./desktop.md) and [docs/mobile.md](./mobile.md) for platform-specific specifications.

---

## 1. Platform & Crate Layout

- **Pure Rust Shared Domain Core (`core/`, crate `engine`, zero UI framework dependencies)**:
  - `ffi/`: Process-wide `Weak`-cached `Arc<FfiSeaowRuntime>` keyed by `(local_dir, config_dir)` shared cleanly between Dart `dart:ffi` (background Isolate) and Android Kotlin UniFFI (`SeaowMediaService` / `SeaowSeaoDataSource`). Exports 5 panic-guarded C-ABI symbols (`seaow_c_version`, `seaow_c_open`, `seaow_c_invoke`, `seaow_c_close`, `seaow_c_free_string`) dispatching 102 canonical operations alongside full UniFFI bindings (`engine_bindgen`).
  - `audio/`: 10-band EQ, EBU R128 loudness normalization, volume-ramp equal-power crossfade math, and streaming quality models.
  - `auth/`: 1-click Google Sign-In and Connect pairing credential storage, `SAPISIDHASH` signing, verified session persistence, and seamless `v1.0.x` `Seaow/Music/{identity.json,master.key}` migration.
  - `catalog/` & `ytm/`: InnerTube domain models & deterministic parsers, 5-layer raw `PL...`/`OLAK`/`RD` playlist normalization & `/next` fallback, Unicode whitespace sanitizer (eliminating narrow no-break space tofu), 4-tier + LRCLIB synced lyrics, zero-jargon localized errors, and authoritative `has_video_clip` detection.
  - `resolver/`: In-process `oxc_parser` + persistent warm QuickJS-NG (`rquickjs`) JS `sig`/`n` challenge solver (~185 ms cold, <5 ms warm, zero `deno`/`yt-dlp`), `WEB_REMIX` ↔ `ANDROID_VR` failover, and automatic stereo non-DRM FLAC/ALAC Lossless selection on `Quality::High`.
  - `taste/`: On-device private `TasteEngine` (`Seaow/Music/taste.json`, `0600`), daypart `ListeningContext::new(local_hour)`, Markov transitions, Anti-15-Skips Session Pivot, non-destructive search re-ranking, `taste_reset`, and `"For You"` (`"Pour vous"`) shelf — wiped on sign-out or account switch.
  - `offline/`: Authenticated `.seao` v2 encrypted offline vault (`ChaCha20-Poly1305` 64 KiB chunks, `HKDF-SHA256`, `OfflineManager`, 64 KiB-aligned HTTP `206` resume, RAM-only decryption, atomic purge on sign-out).
  - `connect/` & `sync/`: Listen Together `AES-256-GCM` E2E (`TogetherRoomSession`, `XXXX-XXXXX` invite codes, `PBKDF2-HMAC-SHA256` 210k), Seaow Connect WS, atomic `AccountSessionGuard`, and Last.fm `auth.getMobileSession` authentication + scrobbling.
  - `desktop/` (`#[cfg(any(target_os = "windows", target_os = "linux"))]` — zero Android binary impact): Pure-Rust primary audio engine (`audio_symphonia`: `symphonia 0.6.1` + `symphonia-opus 0.1.3` + `cpal 0.18.2` ALSA/WASAPI, 10-band RBJ biquad EQ, adaptive loudness normalizer, soft true-peak limiter, cubic Hermite resampler, 2 MiB HTTP range LRU, RAM-only `.seao` v2 `SeaoMediaSource`, lazy dual-deck equal-power crossfade, headless `SimulatedDeck`, plus opt-in legacy `SEAOW_AUDIO_BACKEND=mpv`), ephemeral system Chromium CDP Google auth (zero WebView2), `souvlaki` SMTC (with deferred Win32 `HWND` bind) & MPRIS2, off-UI-thread Discord RPC IPC, `SingleInstanceGuard` + `wakeup.signal`, channel-isolated autostart, and O(1)-RAM streaming Minisign+SHA-256 cross-channel updater.
- **Production Unified Flutter Material Design 3 Client (`apps/flutter/`, `2.4.0+2040000`)**:
  - Single Flutter 3.50 (`useMaterial3: true`) codebase with bundled static `Google Sans` (`400/500/600/700`), strict **Espresso Dark** (`#161210`/`#221C19`/`#F2B880`/`#7CD69B`) & **Crema Light** (`#FFF8F4`/`#F5EAE2`/`#784922`/`#1F7A4C`) + System theme, background-Isolate `SeaowCoreBridge`, GPU `ClipRRect`/`ClipOval`, `PixelWaveScrubber`, and 100% consumer zero-jargon FR/EN localization.
  - **Mobile Android (`apps/flutter/lib/mobile/` + `apps/flutter/android/`, `com.seaow.music`, `versionCode: 2040000` — see [docs/mobile.md](./mobile.md))**: 3-tab liquid-fusing player (`Paroles · Focus · File d'attente` + conditional `Titre | Clip`), reusing hardened native Kotlin Media3 `SeaowMediaService` (`onTaskRemoved` instant stop), `SeaowExoPlayerEngine`, `SeaowSeaoDataSource`, `AndroidAuthFlow`, `AndroidBluetoothRouter`, `AndroidUpdateController`, and strictly `arm64-v8a` `16 KB`-aligned `libengine.so`.
  - **Desktop Windows & Linux (`apps/flutter/lib/desktop/` + `apps/flutter/{windows,linux}/runner/` — see [docs/desktop.md](./docs/desktop.md))**: Frameless responsive Desktop shell (`1440×900` + `372×128` Mini-Player), 2-tab pure-audio Sanctuary (`Paroles · File d'attente`), lean C++ `MethodChannel("com.seaow.music/desktop_window")` (Win11 DWM rounded corners, raw `HWND` export for SMTC, unmaximize-before-mini-resize, close intercept, native tray).
- **Nightly Pure-Native Ultra-Low-Memory Clients (`apps/desktop/native/`, `apps/android/`)**:
  - **Native Desktop (`apps/desktop/native/`, `seaowdesktop`)**: Single-process pure-Rust desktop client wired directly to `engine::desktop::audio_symphonia` (zero `libmpv` / zero `libloading`), `WGPU_POWER_PREFERENCE=low`, strict `12 MiB` byte-budget `ArtworkCache` LRU (`<= 48` entries, `<= 4` sharp `544px` covers), embedded per-channel icons, immediate Fisher-Yates shuffle & exact unshuffle, in-settings `Production | Beta | Nightly` channel switcher + verified cross-channel shadow updater, and zero-`libmpv` Linux `.deb` / Windows NSIS packaging (see [docs/native_desktop.md](./native_desktop.md)).
  - **Native Android (`apps/android/`, Kotlin + Jetpack Compose M3 + Media3)**: Direct UniFFI `libengine.so` client with immediate Fisher-Yates shuffle/unshuffle (`SeaowQueueShuffle.kt`), strict `12 MiB` RAM / `48 MiB` disk Coil 3 budgets + canonical FIFE `-l90-rj` (`256`/`544` px) artwork sizing, Home `Nouveautés` & moods, and in-settings `Production | Beta | Nightly` channel switcher with channel-tinted `SeaowEmblem` (Espresso Dark / Crema Light / Cold Brew Midnight).
- **Compatibility Trees (`apps/desktop/{shell,web}/`)**: Retained version-aligned so existing Cargo workspace and web regression suites remain 100% green.
- **Self-Hosted Backend Services (`services/`)**: `services/web/`, `services/updates/` (`cdn.seaow.com` & `music.seaow.com`), `services/together/`, `services/api/`, `services/stack/`.

---

## 2. Single-Banner Runtime & Storage Hierarchy (`Seaow/Music`)

- **Windows**: `%APPDATA%\Seaow\Music` (config) and `%LOCALAPPDATA%\Seaow\Music` (data, `identity.json`, `master.key`, `taste.json`, `offline/`, `updates/`, `instance.lock`, `wakeup.signal`). Default NSIS install path: `$LOCALAPPDATA\Programs\Seaow Music`.
- **Linux**: `~/.config/Seaow/Music` (`$XDG_CONFIG_HOME/Seaow/Music`) and `~/.local/share/Seaow/Music` (`$XDG_DATA_HOME/Seaow/Music`, including self-extracting `bundle/<ver>/`).
- **Android**: Private Scoped Storage under `Seaow/Music/...` (`filesDir`/`cacheDir`, `.seao` v2 offline vault, `taste.json`, APK update staging, `FileProvider` shares).

---

## 3. Non-Negotiable Playback, UX & Security Invariants

- **Android `AudioFocus` & Swipe-Close Immediate Termination**: Media3 `ExoPlayer` inside `SeaowMediaService` is the sole `AudioFocus` owner. Screen-off and Home preserve background playback; swiping the app task from Recents (`onTaskRemoved`) or `onDestroy` unconditionally stops playback, releases locks, removes the notification, and calls `stopSelf()`.
- **Desktop Close Policy, Mini-Player & Wakeup**: `close_to_tray` defaults to `false` (`✕` quits cleanly; never hides without a real native tray icon). Mini-Player (`372×128`) unmaximizes first before resizing. Second instance writes `wakeup.signal` and exits `0` while primary focuses.
- **Strict Consumer Zero-Jargon & Brand Restraint**: Zero `"Seaow"` text in main chrome (`Settings -> About` only), zero technical/crypto/codec/codename jargon, zero Car Mode, zero marketing tags, zero AI/API-key UI.
- **Zero-Trust Releases & Fast Windows CI**: Never compile Rust or store signing keys on GitHub Actions. Cross-compile `engine.dll` locally (`cargo-xwin`), build the Flutter Windows bundle via `.github/workflows/build_flutter_windows.yml` (`timeout-minutes: 15`), package NSIS/DEB/APK and sign locally via `seaowsign`, deploy and verify HTTPS on `cdn.seaow.com` **before** pushing SSH-signed tag `v2.4.0`, and mirror via `publish_github_release.yml`.

---

## 4. Full Verification Suite

```bash
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc
cargo xwin build --release -p engine --target x86_64-pc-windows-msvc
(cd apps/flutter && flutter analyze && flutter test)
node --test tools/desktop/tests/native_packaging.test.mjs tools/desktop/tests/flutter_packaging.test.mjs
bash apps/android/tests/run_native_tests.sh
node --test tools/android/tests/*.test.cjs
node --test services/api/*.test.mjs services/together/*.test.mjs services/updates/*.test.mjs
pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test
```
