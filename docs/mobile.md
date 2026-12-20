# Seaow Music Mobile (Android — v2.0.0 Full Native)

Platform guide dedicated exclusively to the **Mobile (Android)** build of **Seaow Music**. Read [CONTRIBUTING.md](../CONTRIBUTING.md) and [docs/architecture.md](./architecture.md) before making changes.

> Keep platform boundaries strict: do not alter Desktop layouts or behavior (`apps/desktop/native/`, `apps/desktop/shell/src/desktop/`, `apps/desktop/web/src/lib/desktop/`) from a Mobile task unless coordinating a `core/` contract change. For Desktop, see [docs/desktop.md](./desktop.md) and [docs/native_desktop.md](./native_desktop.md).

---

## 1. Scope & Application Identity

- **Repository**: `https://github.com/aurelienclosson/Music` — **Seaow Music Mobile (Android `v2.0.0`)**.
- **Pure-Native Android Identity**:
  - Package / Application ID: `com.seaow.music`
  - Standalone Version Source of Truth: `apps/android/version.json` (`{"version": "2.0.0", "versionCode": 2000000}`, aligned with `apps/desktop/shell/tauri.android.conf.json`).
  - SDK targets: `compileSdk = 36`, `targetSdk = 35`, `minSdk = 26`.
  - Internal app name (`app_name`): `Seaow Music`; launcher label (`launcher_name` on `MainActivity`): `Music`.
  - Typography: Bundled static `Inter` v4.1 TTFs in `apps/android/app/src/main/res/font/inter_{regular,medium,semibold,bold}.ttf` (never `Inter Tight`).
- **Scoped Storage Hierarchy (`Seaow/Music/...`)**:
  - Jointly implemented in `AndroidStoragePaths.kt` and `core/src/library/paths.rs` under app-private Scoped Storage (`filesDir/Seaow/Music/...`, `cacheDir/Seaow/Music/...`) for config, `identity.json`, `master.key`, `taste.json`, `.seao` v2 offline vault, APK update staging, and `FileProvider` shares (`res/xml/file_paths.xml`).
  - Auto-migrates existing `v1.0.x` `identity.json`, `master.key`, and `.seao` v2 vaults seamlessly on upgrade.
- **Self-Hosted Production Endpoints (`services/`)**:
  - Android APK updates (`services/updates/`): `https://cdn.seaow.com/updates/android/latest.json` (plus `https://music.seaow.com/updates/android/*` alias).
  - Seaow Connect (`services/api/`): `https://api.seaow.com` / `wss://api.seaow.com`.
  - Listen Together E2E (`services/together/`): `wss://together.seaow.com`.

---

## 2. Pure-Native v2.0.0 Architecture (`Jetpack Compose + Media3 + UniFFI`)

Seaow Music `v2.0.0` eliminates Tauri and persistent Chromium WebViews from Android startup and playback:

- **Native Rust Core via UniFFI (`core/` -> `libseaowcore.so`, `arm64-v8a` with 16 KB ELF page alignment)**:
  - `apps/android/app/build.gradle.kts` builds `libseaowcore.so` (`-Wl,-z,max-page-size=16384`) and generates `uniffi.seaowcore` Kotlin bindings (`generateSeaowCoreUniffiKotlin`) via `seaowcore_bindgen`.
  - `bridge/SeaowRuntimeUniffi.kt`, `SeaowRuntimeGateway.kt`, `SeaowRuntimeJson.kt`, and `SeaowRuntimeModels.kt` expose all 54 stateful `FfiSeaowRuntime` methods directly to Kotlin:
    - **185 ms JS Challenge Solver**: Native Rust `oxc_parser` AST extraction + scope-aware tree-shaker + persistent QuickJS-NG (`rquickjs`) realms inside `libseaowcore.so` — zero WebWorker, zero `deno`, zero disk cache.
    - **Automatic Stereo FLAC/ALAC Lossless Readiness**: `best_audio` selects stereo non-DRM FLAC/ALAC streams automatically on `Quality::High` while honoring `Normal`/`Low` bitrate ceilings.
    - **On-Device `TasteEngine` Smart Flow**: `SeaowTasteCoordinator.kt` records implicit playback signals (with local clock hour and Bluetooth/Car Mode flag), runs sub-millisecond `tasteRankQueueJson` Smart Shuffle and Anti-15-Skips Session Pivot after 2 consecutive fast skips, re-ranks search results non-destructively, and powers the local `"Pour toi maintenant"` Home shelf.
- **Pure-Native Compose UI (`apps/android/app/src/main/kotlin/com/seaow/music/ui/`)**:
  - `MainActivity : ComponentActivity()` hosts `SeaowMobileShell` + `SeaowAppViewModel` (`SeaowDetailCoordinator`, `SeaowConnectCoordinator`, `SeaowTasteCoordinator`) with zero mock data and zero startup WebView.
  - Screens & sheets: `SignInScreen`, `HomeScreen`, `ExploreScreen`, `LibraryScreen`, `CollectionDetailScreen`, `ArtistDetailScreen`, `NowPlayingScreen` (symmetrical 3-tab `Lyrics · Focus · Queue`, auto-scrolling synced lyrics in `NowPlayingPanels`, Media3 `PlayerView` Clip mode in `NowPlayingClipStage`, Sleep Timer, Car Mode), `TrackOverflowSheet`, `PlaylistPickerSheet`, `DevicesSheet` (`SORTIE AUDIO` zero software volume slider + live Connect WS & Listen Together E2E), and `SettingsScreen` (sole surface displaying `"Seaow Music"` text in About + live update check).
  - GPU Artwork & Adaptive Contrast: Coil 3 (`SeaowArtwork.kt`, `SeaoCoverFetcher.kt` decrypting `.seao` v2 covers strictly in RAM before SSRF-allowlisted HTTPS fetch) paired with `androidx.palette` WCAG AA (`>= 4.5:1`) adaptive backdrop scrims.
- **Ephemeral Isolated Auth (`AndroidAuthFlow.kt` + `AndroidAuthDialogView.kt`)**:
  - Google sign-in opens an isolated ephemeral framework `android.webkit.WebView` (`androidx.webkit` dependency removed), verifies cookies off-UI-thread via `FfiSeaowRuntime.verifyAndCommitCookies`, clears `CookieManager.removeAllCookies`, and immediately calls `ui.safeDestroy()` so zero WebView remains in RAM.
- **Media3 Playback, Single `AudioFocus` Owner & System Continuity (`media/` & `SeaowMediaService.kt`)**:
  - `SeaowMediaService : MediaLibraryService()` owns `SeaowExoPlayerEngine` directly as the **sole `AudioFocus` owner** (`handleAudioFocus = true`, `handleAudioBecomingNoisy = true`). **Critical invariant: never add a second `AudioFocusRequest` elsewhere.**
  - Declares both `androidx.media3.session.MediaLibraryService` and `android.media.browse.MediaBrowserService` for Android Auto, monochrome `R.drawable.ic_stat_seaow` media notification, `SeaowMediaButtonReceiver` hardware button handling, `AndroidBluetoothRouter` (`Settings.Global.DEVICE_NAME` + post-call SCO recovery + Car Mode Bluetooth disconnect exit), WakeLock/WifiLock screen-off continuity, `SeaowSeaoDataSource` in-RAM `.seao` v2 chunk decryption, lazy `resolveAudioStream` with `notePlaybackFailure` failover, and 8-second `registerPlayback` watch-history ping.

---

## 3. Distribution Flavors & Self-Update Policy

Seaow Music respects Android security boundaries, Samsung Knox / Auto Blocker, and store policies (`allowBackup=false`, `usesCleartextTraffic=false`):

1. **`direct` Flavor (Default — `app/src/direct/AndroidManifest.xml`)**:
   - v2+v3 signed `arm64-v8a` native APK (~13 MB R8-minified) with `REQUEST_INSTALL_PACKAGES` and `UPDATE_PACKAGES_WITHOUT_USER_ACTION`.
   - `AndroidUpdateController.kt` (`AndroidUpdateManifest.kt` + `AndroidUpdateApkValidator.kt`) checks `https://cdn.seaow.com/updates/android/latest.json`, verifies semantic version monotonicity and SHA-256 digest, and exposes `StateFlow<UpdateUiState>` into `SettingsScreen.kt`.
2. **`store` Flavor (Opt-In — `app/src/store/AndroidManifest.xml`)**:
   - Omits sideload permissions entirely and pairs with `AndroidDistributionPolicy.kt` (`getInstallSourceInfo`) to cleanly refuse in-app sideloading when managed by an app store.
3. **Legacy Tooling Compatibility**:
   - Existing verification tests under `tools/android/tests/*.test.cjs` remain maintained while native Gradle builds (`./gradlew :app:assembleDirectRelease` / `:app:assembleStoreRelease`) produce the v2.0.0 pure-native APKs.

---

## 4. Build & Validation Rules

1. **Required Pre-Build Checks**:
   ```bash
   TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
   TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
   bash apps/android/tests/run_native_tests.sh
   node --test tools/android/tests/*.test.cjs
   ```
2. **Native Android Gradle Build (`apps/android/`)**:
   ```bash
   cd apps/android
   ./gradlew --no-daemon :app:testDirectDebugUnitTest :app:assembleDirectRelease :app:assembleStoreRelease
   ```
   - Supply keystore secrets exclusively via out-of-tree environment variables (`SEAOW_ANDROID_KEYSTORE_PATH`, `SEAOW_ANDROID_KEYSTORE_PASS`, `SEAOW_ANDROID_KEY_PASS`) or sign via the Zero-Trust `seaowsign` oracle. Never run Desktop and Android Rust builds concurrently against the same `CARGO_TARGET_DIR`.
