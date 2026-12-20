# Seaow Music Architecture & Invariants (v2.0.0 Full Native)

Technical reference for **Seaow Music** (`https://github.com/aurelienclosson/Music`), shipping the **v2.0.0 Full Native** production cutover across Windows, Linux, and Android. Read [CONTRIBUTING.md](../CONTRIBUTING.md) first for governance, naming rules, and LLM calibration; see [docs/desktop.md](./desktop.md), [docs/native_desktop.md](./native_desktop.md), and [docs/mobile.md](./mobile.md) for platform-specific specifications.

---

## 1. Platform & Crate Layout

- **Pure Rust Shared Domain Core (`core/`, crate `seaowcore`, zero Tauri or UI framework dependencies)**:
  - `audio/`: 10-band EQ, EBU R128 loudness normalization, equal-power crossfade math, and streaming quality models.
  - `auth/`: Google/YouTube Music `SAPISIDHASH` signing, verified session persistence, and seamless v1.0.x `Seaow/Music/{identity.json,master.key}` migration.
  - `catalog/` & `ytm/`: Strongly typed InnerTube domain models (`catalog/model.rs`), deterministic parsers (`catalog/parse/`), and shared HTTP `YtmClient` for Home, Explore, Search, Suggest, Library, Playlists, Artist/Collection pages, and 4-tier + LRCLIB synced lyrics.
  - `resolver/`: Ultra-fast in-process YouTube/InnerTube JS `sig`/`n` challenge solver (`JsChallengeSolver` combining native Rust `oxc_parser` AST extraction + scope-aware tree-shaker + persistent warm QuickJS-NG `rquickjs` realms — **~185 ms cold** on live 3.18 MB `base.js`, **< 5 ms warm**, 64 MiB mem / 2 MiB stack / 2 s deadline, zero external `deno` subprocess, zero disk cache), `InnerTubeStreamResolver`, `WEB_REMIX` ↔ `ANDROID_VR` failover, and automatic **stereo non-DRM FLAC/ALAC Lossless readiness** on `Quality::High` (excluding DRM and multichannel surround).
  - `taste/`: On-device private **`TasteEngine` (Smart Flow)** (`core/src/taste/`) learning strictly locally from implicit listening signals (`Completed`, `Replayed`, `Liked`, `ManualSearchPick`, `FastSkip`, `LateSkip`), with Markov `A -> B` transition flow, daypart + Car/Bluetooth context scoring, **Anti-15-Skips Session Pivot** triggered immediately after 2 consecutive fast skips, non-destructive search re-ranking, and a local daypart `"Pour toi maintenant"` shelf — persisted atomically in `Seaow/Music/taste.json` (`0600`) and wiped on sign-out or account switch.
  - `offline/`: Authenticated `.seao` v2 encrypted offline vault (`ChaCha20-Poly1305` 64 KiB chunks, `HKDF-SHA256`, `OfflineManager`, 64 KiB-aligned HTTP `206` resume, strict media URL allowlists, RAM-only decryption, atomic purge on sign-out).
  - `connect/` & `sync/`: Listen Together `AES-256-GCM` E2E (`PBKDF2-HMAC-SHA256` 210,000 iterations, room-bound AAD, monotonic `seq`), Seaow Connect wire protocol & WebSocket transport, atomic `AccountSessionGuard`, and Last.fm HTTPS scrobbler.
  - `library/`: Private owner-only filesystem helpers (`fs_secure.rs`, `0600`/`0700`) and single-banner `Seaow/Music` storage paths (`paths.rs`).
  - `runtime.rs` & `ffi/`: Unified headless `SeaowRuntime` orchestrating all domain services, exposed via stateful UniFFI `FfiSeaowRuntime` (`seaowcore_bindgen`, 54 methods) for native Kotlin (Android) and future Swift (iOS).
- **Production Native Single-Process Desktop App (`apps/desktop/native/`, crate `seaowdesktop`, binary `seaowmusic` — see [docs/native_desktop.md](./native_desktop.md))**:
  - Pure-Rust GPU-accelerated Desktop client (`iced 0.13` + `wgpu` with `tiny-skia` fallback, embedded static `Inter` TTFs, Nocturne & Daylight parity, GPU cover loader + 4-zone WCAG AA contrast, overscanned zero-seam Living Cover Stage, 120 Hz sinusoidal `PixelWave` progress, strict Desktop 2-tab `Lyrics | Queue` invariant, emblem-only chrome, and Windows PE `"Seaow Music"` metadata).
  - Dynamic in-process `libmpv` FFI (`libmpv-2.dll` / `libmpv.so.2`) with `config=no`, `ytdl=no`, `mpv_client_api_version` arity adaptation, and custom `mpv_stream_cb_add_ro` `seao://` protocol decrypting `.seao` v2 strictly in RAM — running as **1 single `"Seaow Music"` OS process** (~60–85 MB RAM) with zero WebView2, zero WebKit2GTK, zero Deno, and zero `yt-dlp`.
- **Production Pure-Native Android App (`apps/android/`, package `com.seaow.music`, `versionCode: 2000000` — see [docs/mobile.md](./mobile.md))**:
  - Pure Kotlin + Jetpack Compose (Material 3) + Media3 `ExoPlayer` / `MediaLibraryService` + Coil 3 + bundled static `Inter` TTFs + direct UniFFI `libseaowcore.so` (`arm64-v8a` with 16 KB ELF page alignment).
  - Zero Tauri and zero startup WebView: `MainActivity : ComponentActivity()` hosts `SeaowMobileShell` and `SeaowAppViewModel`; Google sign-in uses an isolated ephemeral framework `WebView` destroyed immediately after `FfiSeaowRuntime.verifyAndCommitCookies`.
- **Legacy Compatibility Layer (`apps/desktop/shell/` + `apps/desktop/web/`)**:
  - Retained in the workspace during v2.0.0 transition so existing packaging, manifest verifier (`manifest_verifier`), and web regression suites remain green.
- **Self-Hosted Backend Services (`services/`)**:
  - `services/web/`: Static showcase & download pages (`seaow.com`, `music.seaow.com`).
  - `services/updates/`: Signed Desktop & Android update distribution (`cdn.seaow.com` and `music.seaow.com` alias; `Range 206`/`416`, `ETag`, `no-store` manifests).
  - `services/together/`: E2E Listen Together WebSocket relay (`together.seaow.com`).
  - `services/api/`: Seaow Connect REST + WebSocket service (`api.seaow.com`).
  - `services/stack/`: Docker Compose + Caddy reverse-proxy stack (deployment targets configured strictly via `SEAOW_DEPLOY_USER`, `SEAOW_DEPLOY_HOST`, `SEAOW_DEPLOY_DIR`).

---

## 2. Single-Banner Runtime & Storage Hierarchy (`Seaow/Music`)

Implemented consistently in `core/src/library/paths.rs`, `apps/desktop/native/src/storage/`, and `apps/android/app/src/main/kotlin/com/seaow/music/AndroidStoragePaths.kt`:

- **Windows**: `%APPDATA%\Seaow\Music` (config) and `%LOCALAPPDATA%\Seaow\Music` (data, `identity.json`, `master.key`, `taste.json`, `offline/`, `logs/`, `cache/covers/`, single-instance lock, Shadow Updater `bin\`), with isolated channel siblings `Seaow\Music PTB` and `Seaow\Music Canary`. Default NSIS install location: `$LOCALAPPDATA\Programs\Seaow Music`.
- **Linux**: `~/.config/Seaow/Music` (`$XDG_CONFIG_HOME/Seaow/Music`) and `~/.local/share/Seaow/Music` (`$XDG_DATA_HOME/Seaow/Music`), plus `Music PTB` / `Music Canary` under `Seaow/`.
- **Android**: Private Scoped Storage under `Seaow/Music/...` (`filesDir`/`cacheDir`, offline `.seao` store, `taste.json`, APK staging, `FileProvider` shares).
- **Zero External Directory or Process Leaks**:
  - Never create or pollute external directories (`com.seaow.music`, `deno`, `yt-dlp`, `mpv`).
  - Production Desktop and Android runtimes never spawn `deno.exe`, `yt-dlp.exe`, or persistent WebView browser trees.

---

## 3. Non-Negotiable Playback, Auth & Security Invariants

### Playback & Platform Continuity
- **Android `AudioFocus`**: On v2.0.0 pure-native Android, Media3 `ExoPlayer` inside `SeaowMediaService` (`MediaLibraryService`) is the sole `AudioFocus` owner (`handleAudioFocus = true`, `handleAudioBecomingNoisy = true`). **Never** request a duplicate `AudioFocusRequest` elsewhere.
- **Android Hardware Media Buttons & Continuity**: Preserve `SeaowMediaButtonReceiver.kt`, Bluetooth/Car Mode routing (`AndroidBluetoothRouter.kt`), WakeLock/WifiLock screen-off continuity, and 8-second watch-history registration via `FfiSeaowRuntime.registerPlayback`.
- **Atomic Account Verification & Vault Hygiene**: `AuthStore` + `AccountSessionGuard` verify Google cookies in memory (`ytm.account_menu()`) before committing `identity.json` or rotating `session_epoch`. Verified cross-account switches or sign-out atomically flush catalog caches, reset stream resolvers, purge `.seao` v2 offline vaults, and wipe `TasteEngine` (`taste.json`).
- **Stream Resolution, Lossless & `libmpv`**: `WEB_REMIX` ↔ `ANDROID_VR` failover via `choose_client_order` and `note_playback_failure`; automatic stereo non-DRM FLAC/ALAC selection on `Quality::High` (`best_audio`); `libmpv` `config=no` + `ytdl=no` + in-RAM `seao://` callback decryption.
- **Share Links**: Shared links always target `https://music.youtube.com`, never `youtube.com`.

### Security Posture
- **Zero Secrets in Git**: Never commit `.env` files, private signing keys, keystores, API secrets, or private server IPs/accounts. Operator signing keys live strictly outside the repository.
- **Zero AI UI & Zero User API Key Fields**: Never expose AI chat/badge widgets or user-facing API key inputs in the UI. `TasteEngine` operates 100% on-device with zero network calls and zero AI branding.
- **Hermetic JS Solver Isolation**: `seaowcore::resolver` parses player scripts natively with `oxc_parser` and executes only the tree-shaken slice inside memory-, stack-, and time-bounded QuickJS-NG (`rquickjs`) worker realms with frozen `location` and zero host FS/net/OS globals.
- **Offline `.seao` v2 Encryption**: `ChaCha20-Poly1305` in 64 KiB chunks + `HKDF-SHA256` key derivation + 64 KiB-aligned HTTP `206` resume + `0600`/`0700` permissions + RAM-only decryption + atomic purge on logout.
- **Listen Together E2E**: `AES-256-GCM` with room-bound AAD, monotonic anti-replay `seq`, high-entropy invites, and `PBKDF2-HMAC-SHA256` (210,000 iterations) for short room codes.
- **Legacy Web CSP**: `apps/desktop/web/build/index.html` preserves `script-src 'self'` with zero inline `<script>` tags.

---

## 4. Coordination & Build Rules

1. **Disjoint edits & contract checks**: Any change in `core/`, `services/`, or shared tooling impacts Desktop and Mobile — run all affected test suites.
2. **Sequential native builds**: Do not compile multiple Rust targets, Desktop and Android, or `ptb` and `release` concurrently against the same shared `target/` directory (use sequential execution or isolated `CARGO_TARGET_DIR`).
3. **Default Desktop build channel**: Use `ptb` for development and verification; build or publish `release` only when explicitly requested.

---

## 5. Full Verification Suite

```bash
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc
bash apps/android/tests/run_native_tests.sh
node --test services/api/*.test.mjs services/together/*.test.mjs services/updates/*.test.mjs
node --test tools/desktop/tests/native_packaging.test.mjs
node --test tools/android/tests/*.test.cjs
pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test
```
