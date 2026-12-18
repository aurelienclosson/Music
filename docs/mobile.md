# Seaow Music Mobile (Android)

Platform guide dedicated exclusively to the **Mobile (Android)** build of **Seaow Music**. Read [CONTRIBUTING.md](../CONTRIBUTING.md) and [docs/architecture.md](./architecture.md) before making changes.

> Keep platform boundaries strict: do not alter Desktop layouts or behavior (`apps/desktop/shell/src/desktop/`, `apps/desktop/web/src/lib/desktop/`, `apps/desktop/web/src/lib/components/desktop/`, `@media (min-width: 768px) and (min-height: 500px)`) from a Mobile task unless coordinating a `shared/` contract change. For Desktop, see [docs/desktop.md](./desktop.md).

---

## 1. Scope & Application Identity

- **Repository**: `https://github.com/aurelienclosson/Music` — **Seaow Music Mobile (Android)**.
- **Android Identity**:
  - Package / Application ID: `com.seaow.music` (version and `versionCode` source of truth in `apps/desktop/shell/tauri.android.conf.json`).
  - Internal app name (`app_name`): `Seaow Music`.
  - Home screen / launcher label (`launcher_name` on `MainActivity`): `Music`.
- **Scoped Storage Hierarchy (`Seaow/Music/...`)**:
  - Jointly implemented in `apps/android/app/src/main/kotlin/com/seaow/music/AndroidStoragePaths.kt` and `core/src/library/paths.rs` under app-private Scoped Storage (`filesDir/Seaow/Music/...`, `cacheDir/Seaow/Music/...`) for config, `.seao` offline storage, cache, OTA UI/APK staging, and `FileProvider` shares (`apps/android/app/src/main/res/xml/file_paths.xml`).
- **Self-Hosted Production Endpoints (`services/`)**:
  - Android APK & OTA UI updates (`services/updates/`): `https://cdn.seaow.com/updates/android/*` (plus `https://music.seaow.com/updates/android/*` alias).
  - Seaow Connect (`services/api/`): `https://api.seaow.com` / `wss://api.seaow.com`.
  - Listen Together E2E (`services/together/`): `wss://together.seaow.com`.

---

## 2. Two-Tier Android Update Strategy (Respecting Android & Samsung Knox)

Seaow Music **never** bypasses Android security boundaries, Samsung Knox / Auto Blocker, or Google Play Protect. Because Google Play and Samsung Galaxy Store disallow unofficial clients that stream directly from YouTube Music, Seaow Music separates UI updates from native updates:

1. **Signed OTA UI Bundles (`ui_update` — Primary Channel)**:
   - Rust module `apps/desktop/shell/src/mobile/ui_update/` + frontend store `apps/desktop/web/src/lib/mobile/uiUpdater.svelte.ts` (manifest-gated `minNativeVersionCode` compatibility floor, manifest `https://cdn.seaow.com/updates/android/ui/1/latest.json` and `music.seaow.com` alias).
   - Once the native APK is installed, UI/JS/CSS/translation/player updates ship as **Minisign + SHA-256** signed static bundles under `Seaow/Music/ui-bundles/`, with boot confirmation, `playbackBusy` (`playing || loading || buffering`) reload deferral, and **automatic rollback** to the embedded UI on boot failure—requiring zero APK reinstalls.
   - Cross-platform tooling in `tools/android/`:
     - `classify_android_release.mjs` (and `.ps1`): Classifies diffs into `ui-only` (OTA UI bundle) vs `native-required` (native APK/AAB).
     - `build_ui_bundle.mjs` (and `.ps1`): Captures an isolated strict-CSP web build and signs `manifest.json` / `latest.json`.
     - `deploy_ui_bundle.mjs` (and `.ps1`): Independently verifies the envelope with `--bin manifest_verifier` (`apps/desktop/shell/src/bin/manifest_verifier.rs`) against `apps/android/ui_update_public_key.txt`, then publishes atomically via `tools/shared/publish_updates_ssh.mjs`.
2. **Direct Signed APK (`direct` Default) + Opt-In Store Flavor (`store`)**:
   - **`direct` flavor (default, `apps/android/app/src/direct/AndroidManifest.xml`)**: v2+v3 signed arm64 APK for native Rust/Kotlin/SDK changes (`PackageInstaller` with `REQUEST_INSTALL_PACKAGES` and `UPDATE_PACKAGES_WITHOUT_USER_ACTION`) and honest update guidance (`updateGuidance.ts`), published via `tools/android/deploy_android.mjs` (or `.ps1`).
   - **`store` flavor (opt-in, `--distribution store`, `apps/android/app/src/store/AndroidManifest.xml`)**: Omits sideload permissions and pairs with runtime installer detection (`AndroidDistributionPolicy.kt` via `getInstallSourceInfo`) to cleanly refuse sideloading when managed by an app store.

---

## 3. Architecture & Critical Invariants

- **Mobile Rust Layer (`apps/desktop/shell/src/mobile/`)**:
  - `stream_proxy/`: Token-authenticated loopback HTTP server (`127.0.0.1:0`), strict host and local CORS allowlists, `connect_timeout(8s)` + `read_timeout(25s)`, web `Origin`/`Referer` stripping for non-browser `ANDROID_VR` user-agents, bounded HTTP `Range` (`206 Partial Content`) resume verified via `.is_some_and(...)`, permit release via `tokio::select!` on disconnect, and RAM-only decryption of `.seao` v2 AEAD containers and encrypted covers.
  - `update.rs`: Android APK OTA checker pinned to `https://{cdn,music}.seaow.com/updates/android/latest.json` verifying semantic version and SHA-256 digest.
  - `ui_update/`: Minisign + SHA-256 UI bundle downloader, `minNativeVersionCode` compatibility gate, atomic generation activation, and automatic rollback.
  - `security.rs`: Strict mobile input and origin validation.
- **Native Android Kotlin Layer (`apps/android/app/src/main/kotlin/com/seaow/music/`)**:
  - `MainActivity.kt` (`AndroidWebViewBridge.kt`, `AndroidAuthFlow.kt`, `AndroidAuthDialogView.kt`, `AndroidAuthProbe.kt`, `AndroidBluetoothRouter.kt`, `AndroidMediaDispatch.kt`): `@JavascriptInterface` bridge (`window.__SEAOW_ANDROID__`) enforcing `trustedMainWebView()` on 100% of methods, Google sign-in `CookieManager` flow (`app=desktop`, chained async `clearCookies()`, `CookieManager.flush()` before close, off-UI-thread `HttpURLConnection` `account_menu` fallback, `__SEAOW_ON_ANDROID_AUTH_FAILED__` / `_CANCELLED__` callbacks), WebView wake-up (`onResume()`/`resumeTimers()`), `PendingMediaAction` queue (10 s TTL), hardware Back hook (`__SEAOW_ON_ANDROID_BACK__`), and Car Mode Bluetooth disconnect detection (`__SEAOW_ON_ANDROID_BT_DISCONNECT__`).
  - `SeaowMediaService.kt` (and collaborators): Foreground `mediaPlayback` service (`START_NOT_STICKY`, monochrome `R.drawable.ic_stat_seaow`, `EXTRA_STARTED_FOREGROUND` + `stopSelf()` fallback), `PARTIAL_WAKE_LOCK` + `WifiLock` with `IDLE_LOCK_GRACE_MS = 3500L` grace window, native `MediaSession` (`setMediaButtonReceiver`, API 33+ `setMediaButtonBroadcastReceiver`, `onMediaButtonEvent`, `200 ms` delayed `STATE_PAUSED` re-assertion), and `MediaStyle` notification. **Critical invariant: never add an `AudioFocusRequest` here** (Chromium WebView `AudioFocusDelegateAndroid` owns `AudioFocus`).
  - `SeaowMediaButtonReceiver.kt`: Explicit `ACTION_MEDIA_BUTTON` broadcast receiver for Bluetooth/wired headset controls while paused or screen-off.
  - Policies & helpers: `AndroidMediaPolicy.kt` (bounded JSON parser `MAX_DEPTH = 64`), `AndroidAuthPolicy.kt`, `AndroidStoragePaths.kt`, `AndroidDistributionPolicy.kt`, `AndroidUpdateController.kt`, `AndroidUpdateReceiver.kt`, `AndroidUpdatePolicy.kt`, `AndroidSecurityPolicy.kt`, `AndroidArtworkPolicy.kt`.
- **Mobile Web Audio & Stores (`apps/desktop/web/src/lib/mobile/`, alias `#mobile/*`)**:
  - `webAudioEngine.ts` (and DSP/deck helpers): Awaited singleton `initWebAudioEngine()`, lazy dual-deck WebAudio graph (mounted only when 10-band EQ, normalization, or equal-power crossfade is active), `4.5 s` `stalled` watchdog + `recoverStalledDeck('resume_error')`, exponential `AudioContext.resume()` backoff, `transitionPending` lock continuity on `loading`, and reliable `loaded` → `ended` track chaining.
  - `solver.worker.ts` / `solverWorker.ts` / `solverProtocol.ts`: Isolated WebWorker YouTube JS solver with serialized queue (`pending: 32`), `load` coalescing, and `sweepExpired()` cleanup (zero DOM/Tauri/`__SEAOW_ANDROID__` access).
  - `updater.svelte.ts`, `uiUpdater.svelte.ts` (`playbackBusy` guard), `updateGuidance.ts`, `updateDiagnostics.ts`, `back.ts`, `viewport.ts`, `theme.css`, `seaowLogs.ts`.
- **Mobile Svelte Components (`apps/desktop/web/src/lib/components/mobile/`, portrait `< 768px` & landscape `< 500px` height)**:
  - `layout/`: `MobileTopBar.svelte`, `MobileNav.svelte`.
  - `player/`: `MobilePlayerBar.svelte`.
  - `views/`: `MobileHomeView.svelte`, `MobileLibraryView.svelte`, `MobileSearchView.svelte`, `MobileCollectionView.svelte`, `MobileArtistView.svelte`, `MobileDownloadsView.svelte`, `MobileSongsView.svelte`.
  - `dialogs/`: `MobileSettingsView.svelte`, `MobileSoundSheet.svelte`, `MobileDevicesSheet.svelte`, `MobileLinkedDevicesSheet.svelte`, `MobileQrScannerSheet.svelte`, `MobileTogetherSheet.svelte`, `MobileTrackActionsSheet.svelte`, `MobileUpdateDialog.svelte`, `MobileUiUpdateDialog.svelte`, `MobileLogsSheet.svelte`, and collection/account sheets.
  - `NowPlaying.svelte` (shared): Touch portrait mode, two-column landscape mode, Car Mode with Bluetooth auto-exit, Clip fullscreen mode, and centered `Lyrics · Focus · Queue` mode pill.

---

## 4. Build & Validation Rules

1. **Required Pre-Build Checks**:
   ```bash
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test && pnpm --dir apps/desktop/web build
   node apps/desktop/web/scripts/verifyUiE2e.mjs
   node --test tools/android/tests/*.test.cjs
   bash apps/android/tests/run_native_tests.sh
   ```
   On Windows (optional Android SDK API 36 compilation check):
   ```powershell
   powershell -ExecutionPolicy Bypass -File apps/android/tests/run_native_tests.ps1 -CheckAndroidApi
   ```
2. **Android Release Flow**:
   - Classify first: `node tools/android/classify_android_release.mjs --base <ref> --head HEAD`.
   - `ui-only` release: `node tools/android/build_ui_bundle.mjs` → `node tools/android/deploy_ui_bundle.mjs`.
   - Native signed APK (`direct` default):
     - Linux/macOS: `bash tools/android/build_android.sh --distribution direct --apk-only --no-deploy` → `node tools/android/deploy_android.mjs` (only on explicit request).
     - Windows: `powershell -ExecutionPolicy Bypass -File tools/android/build_android.ps1 -Distribution direct -ApkOnly -NoDeploy`.
   - Supply keystore secrets exclusively via environment variables (`SEAOW_ANDROID_KEYSTORE_PATH`, `SEAOW_ANDROID_KEYSTORE_PASS`, `SEAOW_ANDROID_KEY_PASS`) pointing outside the repository. Never run Desktop and Android builds concurrently.
