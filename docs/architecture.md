# Seaow Music Architecture & Invariants

Technical reference for **Seaow Music** (`https://github.com/aurelienclosson/Music`). Read [CONTRIBUTING.md](../CONTRIBUTING.md) first for governance, naming rules, and LLM calibration; see [docs/desktop.md](./desktop.md), [docs/native_desktop.md](./native_desktop.md), and [docs/mobile.md](./mobile.md) for platform-specific specifications.

---

## 1. Platform & Crate Layout

- **Pure Rust Core (`core/`, crate `seaowcore`, zero Tauri or UI framework dependencies)**:
  - `audio/`: 10-band EQ, loudness normalization, and equal-power crossfade math.
  - `catalog/`: InnerTube models (`model.rs`) and deterministic parsers (`parse/`).
  - `resolver/`: Pure-Rust in-process YouTube/InnerTube JS `sig`/`n` challenge solver (`JsChallengeSolver` powered by sandboxed `boa_engine` behind default feature `js_solver` — zero external `deno` subprocess, zero disk cache) and shared InnerTube format/client failover helpers (`WEB_REMIX` ↔ `ANDROID_VR`, bitrate ceilings, playability classification).
  - `connect/`: Seaow Connect domain boundary.
  - `library/`: Secure filesystem helpers (`fs_secure.rs`, `0600`/`0700` permissions) and cross-platform `Seaow/Music` storage paths (`paths.rs`).
  - `offline/`: Encrypted `.seao` v2 container (`seao.rs` — AEAD chunks, HTTP byte-range parser, strict media URL allowlists).
  - `sync/`: Last.fm signing and parameter allowlist (`lastfm.rs`).
  - `ffi/`: Native `UniFFI` bindings (`seaowcore_bindgen`) for Android Jetpack Compose + Media3 (Kotlin) and future iOS (Swift).
- **Tier B Native Single-Process Desktop App (`apps/desktop/native/`, crate `seaowdesktop`, binary `seaowmusic` — Long-Term Target, see [docs/native_desktop.md](./native_desktop.md))**:
  - Pure-Rust GPU-accelerated Desktop client (`iced` `0.13` + `wgpu` with `tiny-skia` fallback, bundled `Inter` font, Nocturne & Daylight tokens, luminance-aware WCAG AA cover contrast, overscanned zero-seam Living Cover Stage, 120 Hz sinusoidal `PixelWave` progress, strict Desktop 2-tab `Lyrics | Queue` invariant, emblem-only chrome, and Windows PE `"Seaow Music"` process metadata).
  - Dynamic in-process `libmpv` FFI (`libmpv-2.dll` / `libmpv.so.2`) locked to `config=no`, `vo=null`, and `ytdl=no` — converging Desktop on **1 single `"Seaow Music"` OS process** (~60–85 MB RAM) with zero WebView2, zero Chromium/Crashpad, zero Deno, and zero `yt-dlp`.
- **Transitional Desktop & Mobile Tauri Host (`apps/desktop/shell/`, crate `seaow_music_lib`)**:
  - `src/desktop/`: Windows/Linux window management, tray, mini-player, Discord Rich Presence, floating video window, and Minisign Shadow Updater.
  - `src/mobile/`: Android security origin checks (`security.rs`), loopback HTTP `206` stream proxy (`stream_proxy/`), native update checker (`update.rs`), and signed Minisign OTA UI loader (`ui_update/`).
  - `src/shared/`: Tauri commands and runtime wiring (`auth/`, `player/`, `resolve.rs`, `offline/`, `media.rs`, `native/`, `ytm/`, `settings.rs`, `diagnostics.rs`, plus thin re-exports of `seaowcore`), hardened so in-app WebWorker solving takes priority over `deno`, secondary WebViews explicitly confine `.data_directory(...)` under `Seaow/<channel>`, fallback CLI flags pass `--no-cache-dir` / confined `DENO_DIR`, and `libmpv` enforces `config=no` / `ytdl=no`.
  - `src/bin/manifest_verifier.rs`: Standalone offline verifier for signed Android OTA UI envelopes (`--bin manifest_verifier`).
- **Web Frontend (`apps/desktop/web/`, package `seaowmusicweb`)**:
  - Svelte 5 + Tailwind 4 + proprietary **Seaow Nocturne & Daylight** design tokens (`src/lib/design/tokens.css`).
  - Strict separation across `src/lib/{desktop,mobile,shared}/` and `src/lib/components/{desktop,mobile,shared}/`.
  - Strict desktop breakpoint guard: `.seaow-desktop-*` / `.seaow-mobile-*` (`@media (min-width: 768px) and (min-height: 500px)`) preserving mobile landscape layouts (`844×390`, `640×360`) and `>= 40px` touch targets.
- **Native Android Layer (`apps/android/`)**:
  - Package `com.seaow.music`, `app_name = "Seaow Music"`, `launcher_name = "Music"`.
  - Kotlin services, security policies, `direct` vs `store` manifests (`app/src/{main,direct,store}/`), resources, and JVM unit tests (`apps/android/tests/run_native_tests.{sh,ps1}`).
- **Self-Hosted Backend Services (`services/`)**:
  - `services/web/`: Static showcase & download pages (`seaow.com`, `music.seaow.com`).
  - `services/updates/`: Signed Desktop & Android update distribution (`cdn.seaow.com` and `music.seaow.com` alias; `Range 206`/`416`, `ETag`, `no-store` manifests).
  - `services/together/`: E2E Listen Together WebSocket relay (`together.seaow.com`).
  - `services/api/`: Seaow Connect REST + WebSocket service (`api.seaow.com`; modularized into `db.mjs`, `connectHub.mjs`, `routes.mjs`, `server.mjs`).
  - `services/stack/`: Docker Compose + Caddy reverse-proxy stack (deployment targets are configured strictly via environment variables `SEAOW_DEPLOY_USER`, `SEAOW_DEPLOY_HOST`, `SEAOW_DEPLOY_DIR`).

---

## 2. Single-Banner Runtime & Storage Hierarchy (`Seaow/Music`)

Implemented consistently in `core/src/library/paths.rs`, `apps/desktop/native/src/storage/`, and `apps/android/app/src/main/kotlin/com/seaow/music/AndroidStoragePaths.kt`:

- **Windows**: `%APPDATA%\Seaow\Music` (config) and `%LOCALAPPDATA%\Seaow\Music` (data, offline `.seao`, logs, single-instance lock, cache, transitional `EBWebView`, Shadow Updater `bin\`), with isolated channel siblings `Seaow\Music PTB` and `Seaow\Music Canary`.
- **Linux**: `~/.config/Seaow/Music` (`$XDG_CONFIG_HOME/Seaow/Music`) and `~/.local/share/Seaow/Music` (`$XDG_DATA_HOME/Seaow/Music`), plus `Music PTB` / `Music Canary` under `Seaow/`.
- **Android**: Private Scoped Storage under `Seaow/Music/...` (`filesDir`/`cacheDir`, offline store, OTA UI/APK staging, `FileProvider` shares).
- **Zero External Directory or Process Leaks**:
  - Never create or pollute external directories such as `%LOCALAPPDATA%\com.seaow.music`, `%APPDATA%\com.seaow.music`, `%LOCALAPPDATA%\deno`, `%LOCALAPPDATA%\yt-dlp`, `%APPDATA%\mpv`, `~/.local/share/com.seaow.music`, `~/.cache/deno`, `~/.cache/yt-dlp`, or `~/.config/mpv`.
  - Desktop runtime execution avoids spawning external `deno.exe` or `yt-dlp.exe` child processes (using in-process `seaowcore::resolver` / in-app WebWorker solving and `libmpv` with `config=no`, `ytdl=no`), converging on a single `"Seaow Music"` OS process in `apps/desktop/native/`.

---

## 3. Non-Negotiable Playback, Auth & Security Invariants

### Playback & Platform Continuity
- **Android `AudioFocus`**: Chromium WebView (`AudioFocusDelegateAndroid`) is the sole owner of `AudioFocus`. **Never** request a second `AUDIOFOCUS_GAIN` in `SeaowMediaService.kt` or its collaborators.
- **Android Hardware Media Buttons**: Preserve `SeaowMediaButtonReceiver.kt`, `setMediaButtonReceiver` / `setMediaButtonBroadcastReceiver` (API 33+), `200 ms` delayed `STATE_PAUSED` re-assertion, and active `navigator.mediaSession` handlers with `300 ms` deduplication.
- **Screen-Off Track Chaining**: Emit `loading` before `resolver.resolve`, maintain `transitionPending` + `IDLE_LOCK_GRACE_MS = 3500L` WakeLock/WifiLock grace, guarantee `loaded` before `ended`, chain `next(true)` on end-of-track errors, and guard OTA UI reloads with `playbackBusy`.
- **First-Try Mobile Sign-In**: `verify_and_apply_mobile_cookies` in `apps/desktop/shell/src/shared/auth/` validates `ytm.account_menu()` in memory before writing `identity.json` or purging offline data (atomic `session_epoch` rollback, `CookieManager.flush()` before closing auth WebView, `initWebAudioEngine()` awaited before `auth.init()`/`login()`).
- **Stream Resolution & `libmpv`**: `ANDROID_VR` priority on Android, `ANDROID_VR` fallback on Desktop, `ANDROID_VR` ↔ `WEB_REMIX` failover via `Resolver::invalidate_stream` and `seaowcore::resolver::choose_client_order`, `libmpv` `config=no` + `ytdl=no`, `cache-pause-wait=2.0`, `demuxer-readahead-secs=180`, HTTP reconnect via `stream-lavf-o`, and `206 Range` resume verified via `.is_some_and(...)`.
- **Share Links**: Shared links always target `https://music.youtube.com`, never `youtube.com`.

### Security Posture
- **Zero Secrets in Git**: Never commit `.env` files, private signing keys, keystores, API secrets, or private server IPs/accounts. Operator signing keys live strictly outside the repository.
- **Zero AI UI & Zero User API Key Fields**: Never expose AI chat/badge widgets or user-facing API key inputs in the UI.
- **Strict CSP**: `script-src 'self'` with **zero inline `<script>` tags** in `apps/desktop/web/build/index.html` (`bootTheme.js`, `bootCss.js`, `kitBoot.js` externalized by `externalizeInlineScripts.mjs`).
- **Capability, Origin & Solver Isolation**: Hermetic in-process `boa_engine` JS sandbox (`seaowcore::resolver`, zero host FS/net/OS globals), isolated Tauri capabilities (`seaow-ui-v1`), `require_main_window` guards on sensitive IPC commands, `trustedMainWebView()` origin checks on 100% of Android `@JavascriptInterface` methods, strict WebSocket origin validation, sanitized custom CSS (`customCss.svelte.ts`), HTTPS validation for external URLs (`open.ts`), and serialized WebWorker JS solver (`solver.worker.ts`).
- **Offline `.seao` v2 Encryption**: `ChaCha20-Poly1305` in 64 KiB chunks + `HKDF-SHA256` key derivation + 64 KiB-aligned HTTP `206` resume + `0600`/`0700` permissions + RAM-only decryption + atomic purge on logout.
- **Listen Together E2E**: `AES-256-GCM` with room-bound AAD, monotonic anti-replay sequence numbers (`seq`), high-entropy invites by default, and `PBKDF2-SHA256` (210,000 iterations) for short room codes.

---

## 4. Coordination & Build Rules

1. **Disjoint edits & contract checks**: Any change in `core/`, `apps/desktop/shell/src/shared/`, `apps/desktop/web/src/lib/shared/`, `apps/desktop/web/src/lib/components/shared/`, Tauri configs, or `services/` impacts Desktop (`native` and `shell`) and Mobile — run all affected test suites.
2. **Sequential native builds**: Do not compile multiple Rust targets, Desktop and Android, or `ptb` and `release` concurrently against the same shared `target/` and web build directory (use sequential execution or isolated `CARGO_TARGET_DIR` paths).
3. **Default Desktop build channel**: Use `ptb` for development and verification; build or publish `release` only when explicitly requested.

---

## 5. Full Verification Suite

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo clippy --manifest-path apps/desktop/native/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path apps/desktop/native/Cargo.toml
cargo check --manifest-path apps/desktop/shell/Cargo.toml --bin manifest_verifier --example verify_android_ui_bundle
pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test && pnpm --dir apps/desktop/web build
node --test services/*/*.test.mjs
node --test tools/android/tests/*.test.cjs
bash apps/android/tests/run_native_tests.sh
```
