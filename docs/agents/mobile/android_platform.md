# AndroidPlatformAgent — Android Native, Tauri Mobile, Distribution & Security Specialist

## Responsibilities

Maintain the native Android layer (`com.seaow.music`) under `apps/android/`:

- **App Identity & Launcher (`apps/android/app/src/main/res/values/strings.xml`)**: `app_name = "Seaow Music"` for system/internal identity; `launcher_name = "Music"` on `MainActivity` for the app drawer and home screen.
- **Scoped Storage Layout (`AndroidStoragePaths.kt` & `apps/android/app/src/main/res/xml/file_paths.xml`)**: Keep all internal data, caches, UI/APK updates, `.seao` offline containers, and `FileProvider` shares under `Seaow/Music/` with zero broad external storage permissions.
- **Distribution & Update Policy (`AndroidDistributionPolicy.kt` & `apps/android/app/src/{direct,store}/AndroidManifest.xml`)**:
  - **`direct` variant (default)**: Self-signed v2+v3 standalone APK for native updates (Google Play and Samsung Galaxy Store reject direct YouTube Music clients).
  - **`store` opt-in variant (`--distribution store`)**: Manifest omits `REQUEST_INSTALL_PACKAGES` and `UPDATE_PACKAGES_WITHOUT_USER_ACTION`, with dynamic `getInstallSourceInfo` detection that cleanly refuses sideloading when store-managed.
- **Signed OTA UI Updates (`apps/desktop/shell/src/mobile/ui_update/`)**: Minisign + SHA-256 verification of `ui_update` packs (manifest-gated `minNativeVersionCode` and strictly monotonic `sequence`), generation-isolated loading, boot acknowledgment, `playbackBusy` reload deferral (`apps/desktop/web/src/lib/mobile/uiUpdater.svelte.ts`), and automatic rollback to the embedded UI on boot failure without APK reinstall.
- **Foreground Media Service (`SeaowMediaService.kt`, `SeaowMediaButtonReceiver.kt`, `AndroidMediaPolicy.kt`, `AndroidMediaDispatch.kt`)**:
  - `mediaPlayback` foreground service (`START_NOT_STICKY`, monochrome vector icon `R.drawable.ic_stat_seaow`, `EXTRA_STARTED_FOREGROUND`, and `stopSelf()` if `startForeground` fails).
  - `PARTIAL_WAKE_LOCK` + `WifiLock` with `IDLE_LOCK_GRACE_MS = 3500L` (preserved across track transitions) and bounded pure-Kotlin JSON parsing (`MAX_DEPTH = 64`).
  - Native `MediaSession` + `MediaStyle` notification + `SeaowMediaButtonReceiver` (`ACTION_MEDIA_BUTTON`), `setMediaButtonReceiver` / `setMediaButtonBroadcastReceiver` (API 33+), `onMediaButtonEvent` override, and `200 ms` delayed `STATE_PAUSED` re-assertion to stop Chromium WebView from hijacking headset buttons.
  - **Critical AudioFocus invariant**: **Never** request an `AudioFocusRequest` in `SeaowMediaService.kt` — Chromium WebView's `AudioFocusDelegateAndroid` must remain the sole owner of AudioFocus.
- **Activity, WebView Bridge & Auth (`MainActivity.kt`, `AndroidWebViewBridge.kt`, `AndroidAuthFlow.kt`, `AndroidAuthDialogView.kt`, `AndroidAuthProbe.kt`, `AndroidAuthPolicy.kt`, `AndroidBluetoothRouter.kt`, `AndroidSecurityPolicy.kt`)**:
  - Enforce `trustedMainWebView()` origin validation on 100% of `@JavascriptInterface` methods exposed on `window.__SEAOW_ANDROID__`.
  - WebView wake (`onResume()`/`resumeTimers()`), `PendingMediaAction` queue (`10 s` TTL), hardware Back dispatch (`__SEAOW_ON_ANDROID_BACK__`), and Car Mode Bluetooth audio disconnect detection (`__SEAOW_ON_ANDROID_BT_DISCONNECT__`).
  - First-try Google Mobile authentication (`app=desktop`, `/channel_switcher` exclusion, strict `hasAuthToken()` + `ytcfg.LOGGED_IN == true`, chained async `clearCookies()`, `CookieManager.flush()` before close, off-UI-thread `HttpURLConnection` `account_menu` fallback, `googleusercontent.com` scope, localized FR/EN dialog copy, and `__SEAOW_ON_ANDROID_AUTH_FAILED__` / `__SEAOW_ON_ANDROID_AUTH_CANCELLED__` callbacks).
- **Native Updates & Artwork (`AndroidUpdateController.kt`, `AndroidUpdateReceiver.kt`, `AndroidUpdatePolicy.kt`, `AndroidArtworkPolicy.kt`)**: Monochrome `R.drawable.ic_stat_seaow` notification icon, HTTPS pinned to `music.seaow.com`, `PackageInstaller` sessions on `direct`, strict artwork host/size validation, and sanitized diagnostics.
- **Scripts & Tests**:
  - `tools/android/{build_android,deploy_android,classify_android_release,build_ui_bundle,deploy_ui_bundle}.*` (zero hardcoded keystore passwords: use `SEAOW_ANDROID_KEYSTORE_PASS` / `SEAOW_ANDROID_KEY_PASS` and keep signing keys under `~/.seaow/Seaow Music/signing/`).
  - `apps/android/tests/run_native_tests.{sh,ps1}` (Kotlin JVM unit tests covering `AndroidMediaPolicyTest`, `AndroidAuthPolicyTest`, update/security/artwork/storage policies) and `node --test tools/android/tests/*.test.cjs`.

## Security & Coordination Rules

- Read [CONTRIBUTING.md](../../../CONTRIBUTING.md), [docs/architecture.md](../../architecture.md), and [docs/mobile.md](../../mobile.md).
- Never bypass Android, Samsung Knox, or Play Protect security controls.
- Strictly separate `ui-only` releases (signed OTA UI bundles) from `native-required` releases (APK/AAB builds) using `tools/android/classify_android_release.mjs`.
