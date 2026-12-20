# Seaow Music Architecture & Invariants (v2.3.0 Full Native)

Technical reference for **Seaow Music** (`https://github.com/aurelienclosson/Music`), shipping the **v2.3.0 Full Native** architecture across Windows, Linux, and Android. Read [CONTRIBUTING.md](../CONTRIBUTING.md) first for governance, naming rules, and LLM calibration; see [docs/desktop.md](./desktop.md), [docs/native_desktop.md](./native_desktop.md), and [docs/mobile.md](./mobile.md) for platform-specific specifications.

---

## 1. Platform & Crate Layout

- **Pure Rust Shared Domain Core (`core/`, crate `seaowcore`, zero Tauri or UI framework dependencies)**:
  - `audio/`: 10-band EQ, EBU R128 loudness normalization, volume-ramp equal-power crossfade math, and streaming quality models.
  - `auth/`: 1-click Google Sign-In and Connect pairing credential storage, `SAPISIDHASH` signing, verified session persistence, and seamless `v1.0.x` `Seaow/Music/{identity.json,master.key}` migration.
  - `catalog/` & `ytm/`: Strongly typed InnerTube domain models (`catalog/model.rs`), deterministic parsers (`catalog/parse/`), shared HTTP `YtmClient` (Home, Explore, Search, Suggest, Library, Playlists, Artist/Collection pages, 4-tier + LRCLIB synced lyrics), zero-jargon localized core errors, and **authoritative `has_video_clip` detection** (`true` strictly when InnerTube metadata provides a genuine video/music-video counterpart via `videoType`, `musicVideoType`, or counterpart video ID — never unconditionally on audio tracks).
  - `resolver/`: Ultra-fast in-process YouTube/InnerTube JS `sig`/`n` challenge solver (`JsChallengeSolver` combining native Rust `oxc_parser` AST extraction + scope-aware tree-shaker + persistent warm QuickJS-NG `rquickjs` realms — **~185 ms cold** on live 3.18 MB `base.js`, **< 5 ms warm**, 64 MiB mem / 2 MiB stack / 2 s deadline, zero external `deno` subprocess, zero disk cache), `InnerTubeStreamResolver`, `WEB_REMIX` ↔ `ANDROID_VR` failover, and automatic **stereo non-DRM FLAC/ALAC Lossless selection** on `Quality::High` (excluding DRM and multichannel surround).
  - `taste/`: On-device private **`TasteEngine`** (`core/src/taste/`) learning locally from implicit listening signals (`Completed`, `Replayed`, `Liked`, `ManualSearchPick`, `FastSkip`, `LateSkip`), with Markov `A -> B` transition flow, strictly daypart-based `ListeningContext::new(local_hour: u8)` scoring, backward-compatible `#[serde(default)]` `Seaow/Music/taste.json` (`0600`) deserialization, `SeaowRuntime::reset_taste_profile` / UniFFI `FfiSeaowRuntime::taste_reset` (powering the discreet recommendation reset action in Account settings), **Anti-15-Skips Session Pivot** after 2 consecutive fast skips, non-destructive search re-ranking, and personalized `"For You"` (`"Pour vous"`) Home recommendations — wiped on sign-out or account switch.
  - `offline/`: Authenticated `.seao` v2 encrypted offline vault (`ChaCha20-Poly1305` 64 KiB chunks, `HKDF-SHA256`, `OfflineManager`, 64 KiB-aligned HTTP `206` resume, strict media URL allowlists, RAM-only decryption, atomic purge on sign-out).
  - `connect/` & `sync/`: Listen Together `AES-256-GCM` E2E (`TogetherRoomSession`, 1-tap checksummed `XXXX-XXXXX` 9-character room invite codes via `generate_together_short_code()` / `derive_together_short_code(code)`, `TogetherMessagePayload::{Transport, Seek, Track, Queue}` synchronization across Desktop and Android, `PBKDF2-HMAC-SHA256` 210,000 iterations, room-bound AAD, monotonic `seq`), Seaow Connect WebSocket transport, atomic `AccountSessionGuard`, and Last.fm `auth.getMobileSession` username+password authentication (`lastfm_authenticate`, `lastfm_disconnect`, `lastfm_connected_username`) + HTTPS scrobbling persisted strictly inside `Seaow/<channel>` / app-private storage with zero user-supplied API keys.
  - `library/`, `runtime.rs`, & `ffi/`: Private owner-only filesystem helpers (`fs_secure.rs`, `0600`/`0700`), single-banner `Seaow/Music` storage paths (`paths.rs`), unified `SeaowRuntime`, and stateful UniFFI `FfiSeaowRuntime` (`seaowcore_bindgen`) consumed by native Kotlin (Android) and future Swift (iOS).
- **Production Native Single-Process Desktop App (`apps/desktop/native/`, crate `seaowdesktop`, canonical Windows binary `seaow-music.exe`, Linux `seaow-music-linux-x86_64` — see [docs/native_desktop.md](./native_desktop.md)) & Packaging (`tools/desktop/`)**:
  - Pure-Rust GPU-accelerated Desktop client (`iced 0.13` + `wgpu` with `tiny-skia` fallback, embedded static `Google Sans` `400/500/600/700` TTFs, **Espresso Dark** `#161210` / `#F2B880` & **Crema Light** `#FFF8F4` / `#784922` Material 3 Expressive tokens, `2×` HiDPI Lanczos3 analytical-SDF rounded covers/banners, `256×256` `f32` blur + IGN-dithered Sanctuary aura & 2D-feathered `75%`-height cover stage with localized WCAG AA scrim, pure audio 2-tab `Lyrics | Queue` Sanctuary with borderless auto-scrolling centered lyrics and zero video/clip toggle, hover-only frosted card quick-play buttons, unified sortable track table, multi-column Library grids, anchored `Devices`/`Account` popovers, `60Hz` visible-only animation ticks decoupled from `250ms` command/wakeup polling, default `close_to_tray: false` with optional native system tray icon, confined `instance.lock` + `wakeup.signal` single-instance foreground wakeup, and background streaming self-updater with `10s`/`15s`/`300s` timeouts dropping `SingleInstanceGuard` before 1-click restart).
  - Dynamic in-process `libmpv` FFI (`libmpv-2.dll` / `libmpv.so.2`) with `vo=null`, `config=no`, `ytdl=no`, volume-ramp crossfade, `mpv_client_api_version` arity adaptation, and custom `mpv_stream_cb_add_ro` `seao://` RAM-only decryption — running as **1 single `"Seaow Music"` OS process** (~60–85 MB RAM) with zero WebView2, zero WebKit2GTK, zero Deno, and zero `yt-dlp`.
- **Production Pure-Native Android App (`apps/android/`, package `com.seaow.music`, `versionCode: 2030000` — see [docs/mobile.md](./mobile.md)) & Packaging (`tools/android/`)**:
  - Pure Kotlin + Jetpack Compose Material 3 + Media3 `ExoPlayer` / `SeaowMediaService` (`MediaLibraryService`) + Coil 3 + bundled `Google Sans` TTFs + direct UniFFI `libseaowcore.so` (`arm64-v8a` with 16 KB ELF page alignment) + resilient off-UI-thread (`Dispatchers.IO`) `SeaowRuntimeHost.getOrOpen` startup with recovery UI.
  - Immediate playback termination and foreground notification dismissal on app task swipe-close (`SeaowMediaService.onTaskRemoved`) while preserving lockscreen and Home-background playback; background automatic OTA self-updater (`AndroidUpdateController` + `PackageInstaller` with `AndroidUpdatePolicy.canStart` supporting `""`, `"idle"`, `"available"`, `"completed"`, `"error"`, `"cancelled"`, `"versionCode"` in `latest.json`, confirmation recovery UI, and 1-tap update banner); conditional `Track | Video` (`Titre | Clip`) shown strictly when `has_video_clip == true`; symmetrical 3-tab `Lyrics · Focus · Queue` preserving center `Focus`; `Sleep Timer` & `Share` inside `···` `TrackOverflowSheet`; `ExoPlayer.setPreferredAudioDevice` Bluetooth routing; M3 Expressive `CircleShape` pills & 2-column Library cover grids.
- **Pre-WebView Reference UI (`apps/desktop/web/`) & Legacy Workspace Shim (`apps/desktop/shell/`)**:
  - `apps/desktop/web/` serves as the pre-WebView SvelteKit UX, interaction, and Espresso/Crema CSS design-token reference; `apps/desktop/shell/` remains in the Cargo workspace strictly for `manifest_verifier` regression continuity and is never shipped as a runtime binary.
- **Self-Hosted Backend Services (`services/`)**:
  - `services/web/` (`seaow.com`, `music.seaow.com`), `services/updates/` (`cdn.seaow.com` & `music.seaow.com` signed Desktop/Android OTA distribution with `Range 206`/`416`, `ETag`, `no-store` manifests), `services/together/` (`together.seaow.com` E2E WebSocket relay), `services/api/` (`api.seaow.com` Connect REST + WebSocket relay), `services/stack/` (Docker Compose + Caddy stack configured strictly via `SEAOW_DEPLOY_*`).

---

## 2. Single-Banner Runtime & Storage Hierarchy (`Seaow/Music`)

Implemented consistently in `core/src/library/paths.rs`, `apps/desktop/native/src/storage/`, and `apps/android/app/src/main/kotlin/com/seaow/music/AndroidStoragePaths.kt`:

- **Windows**: `%APPDATA%\Seaow\Music` (config) and `%LOCALAPPDATA%\Seaow\Music` (data, `identity.json`, `master.key`, `taste.json`, `offline/`, `logs/`, `cache/covers/`, `instance.lock`, `wakeup.signal`, confined temporary staging files, and canonical Shadow Updater `bin\seaow-music.exe`), with isolated siblings `Seaow\Music PTB` and `Seaow\Music Canary`. Default NSIS install path: `$LOCALAPPDATA\Programs\Seaow Music`.
- **Linux**: `~/.config/Seaow/Music` (`$XDG_CONFIG_HOME/Seaow/Music`) and `~/.local/share/Seaow/Music` (`$XDG_DATA_HOME/Seaow/Music`), plus `Music PTB` / `Music Canary` under `Seaow/`.
- **Android**: Private Scoped Storage under `Seaow/Music/...` (`filesDir`/`cacheDir`, `.seao` v2 offline vault, `taste.json`, APK update staging, `FileProvider` shares).
- **Zero External Directory or Process Leaks**: All runtime and temporary files stay strictly confined inside `Seaow/<channel>` (never polluting `com.seaow.music`, `deno`, `yt-dlp`, `mpv`, or global OS temp folders, and never spawning `deno.exe`, `yt-dlp.exe`, or persistent WebView processes).

---

## 3. Non-Negotiable Playback, UX & Security Invariants

### Playback & Lifecycle Continuity
- **Android `AudioFocus` & Swipe-Close Immediate Termination**: Media3 `ExoPlayer` inside `SeaowMediaService` (`MediaLibraryService`) is the sole `AudioFocus` owner (`handleAudioFocus = true`, `handleAudioBecomingNoisy = true`). Locking the screen or pressing Home preserves uninterrupted background playback, whereas swiping the app task closed from Android Recents (`onTaskRemoved`) or service teardown (`onDestroy`) unconditionally pauses/stops `ExoPlayer`, releases `SeaowMediaLocks` (also released immediately on stalled buffering, idle, or error), removes the foreground notification, calls `stopSelf()`, and nulls `sharedEngine`. Secondary video `ExoPlayer` pauses immediately on `Lifecycle.Event.ON_STOP`.
- **Android Hardware Media Buttons & Bluetooth Routing**: Preserve `SeaowMediaButtonReceiver.kt`, `ExoPlayer.setPreferredAudioDevice` Bluetooth audio routing (`AndroidBluetoothRouter.kt`), and 8-second watch-history registration via `FfiSeaowRuntime.registerPlayback`.
- **Desktop Close Policy, Optional Tray & Single-Instance Wakeup**: `close_to_tray` defaults to `false` (`✕` quits cleanly by default; the app never launches hidden without an active system tray icon). When `close_to_tray` is enabled, a real native system tray icon is registered. Launching a second instance writes a wakeup token to `Seaow/<channel>/wakeup.signal` and exits `0` while the primary instance restores and focuses its window.
- **Atomic Account Verification & Stream Continuity**: `AuthStore` + `AccountSessionGuard` verify Google credentials in memory before committing `identity.json` or rotating `session_epoch`; sign-out or cross-account switch atomically purges catalog caches, `.seao` v2 vaults, and `taste.json`. Shared links always target `https://music.youtube.com`.

### Design System & Strict Consumer Zero-Jargon UX Policy
- **Espresso Dark & Crema Light + Material 3 Expressive**: Canonical **Espresso Dark** (`#161210` surface / `#F2B880` primary) and **Crema Light** (`#FFF8F4` surface / `#784922` primary) tokens, bundled `Google Sans` (`400/500/600/700`), `CircleShape` pills, **100% round Play/Pause buttons**, crisp rounded covers/banners, and emblem-only main chrome (`"Seaow"` / `"Seaow Music"` text appears exclusively in `Settings -> About`).
- **100% Consumer Zero-Jargon Copy**: Never display technical, cryptographic, codec, internal codename, or diagnostic identifiers (`.seao v2`, `ChaCha20`, `AES-256-GCM`, `Minisign`, `-14 LUFS`, `cos/sin`, `lavfi`, `rquickjs`, manual cookie/`authuser` import forms, raw filesystem paths, raw state-machine enums, or developer log consoles) anywhere in user-facing French/English UI or Penpot mockups. Both Desktop and Android provide `Français / English` localization, 1-click Google Sign-In, Last.fm username+password sign-in, and discreet `"Reset my recommendations"` (`"Réinitialiser mes recommandations"`).

### Security Posture
- **Zero Secrets in Git & Zero AI / API Key UI**: Never commit `.env` files, signing keys, keystores, tokens, or private server IPs/accounts, and never expose AI widgets or user API-key inputs.
- **Hermetic Sandboxing & Authenticated Cryptography**: `oxc_parser` + bounded QuickJS-NG (`rquickjs`) JS challenge isolation; `.seao` v2 `ChaCha20-Poly1305` RAM-only offline decryption; Listen Together `AES-256-GCM` E2E with room-bound AAD and monotonic `seq`; Minisign + SHA-256 update verification; and reference web `script-src 'self'` CSP (zero inline `<script>` tags).

---

## 4. Coordination, Release Ordering & Full Verification Suite

1. **Cross-platform contract discipline**: Changes in `core/`, `services/`, or shared tooling must pass Desktop, Android, and packaging suites. Run native Rust/Gradle builds sequentially (or with isolated `CARGO_TARGET_DIR`), defaulting to `ptb` during development.
2. **Release ordering invariant**: Live CDN deployments (`tools/desktop/deploy_updates.mjs` and `tools/android/deploy_android.mjs`) must complete and pass HTTPS verification on `cdn.seaow.com` / `music.seaow.com` **before** pushing SSH-signed git tag `v2.3.0` or triggering `publish_github_release.yml`.

```bash
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc
node --test tools/desktop/tests/native_packaging.test.mjs
bash apps/android/tests/run_native_tests.sh
node --test tools/android/tests/*.test.cjs
node --test services/api/*.test.mjs services/together/*.test.mjs services/updates/*.test.mjs
pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test
```
