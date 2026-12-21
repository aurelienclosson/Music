# Seaow Music Mobile (Android — v2.4.0 Unified Flutter Material Design 3)

Platform guide dedicated exclusively to the **Mobile (Android)** build of **Seaow Music**. Read [CONTRIBUTING.md](../CONTRIBUTING.md) and [docs/architecture.md](./architecture.md) before making changes.

> Keep platform boundaries strict: do not alter Desktop layouts or behavior (`apps/flutter/lib/desktop/`, `apps/flutter/{windows,linux}/`, `apps/desktop/`) from a Mobile task unless coordinating a `core/` or shared Flutter contract change. For Desktop, see [docs/desktop.md](./desktop.md).

---

## 1. Scope & Application Identity

- **Repository**: `https://github.com/aurelienclosson/Music` — **Seaow Music Mobile (Android `v2.4.0`)**.
- **Android Application Identity (`apps/flutter/android/`)**:
  - Package / Application ID: `com.seaow.music` (seamless upgrade over `v2.3.0`).
  - Version: `2.4.0` / `versionCode: 2040000` (`apps/flutter/pubspec.yaml`, `apps/flutter/android/app/build.gradle.kts`, mirrored in `apps/android/version.json`).
  - SDK targets: `compileSdk = 36`, `targetSdk = 35`, `minSdk = 26`, NDK `27.2.12479018`, strictly `arm64-v8a` with `16 KB` ELF page alignment (`-Wl,-z,max-page-size=16384`, non-arm64 JNA libs excluded).
  - Internal app name (`app_name`): `Seaow Music`; launcher label: `Music`.
  - Design Tokens & Typography: **Espresso Dark** (`#161210` / `#F2B880`) and **Crema Light** (`#FFF8F4` / `#784922`) Material Design 3 tokens paired with bundled static `Google Sans` (`400/500/600/700`).
- **Scoped Storage Hierarchy (`Seaow/Music/...`)**: App-private `filesDir/Seaow/Music/...` and `cacheDir/Seaow/Music/...` for `identity.json`, `master.key`, `taste.json`, `.seao` v2 offline vault, APK update staging, and `FileProvider` shares.
- **Self-Hosted Production Endpoints**: `https://cdn.seaow.com/updates/android/latest.json`, `https://api.seaow.com`, `wss://together.seaow.com`.

---

## 2. Unified Flutter M3 + Native Kotlin Media3 Architecture (`v2.4.0`)

- **Shared Rust Runtime (`libseaowcore.so`, `arm64-v8a`, `16 KB` ELF)**:
  - Co-locates BOTH C-ABI (`seaow_c_*` consumed by Flutter Dart background Isolate via `dart:ffi`) AND UniFFI (`uniffi_seaowcore_*` consumed by Kotlin `SeaowMediaService` / `SeaowSeaoDataSource`) in the same `.so`, backed by the process-wide `Weak`-cached `Arc<FfiSeaowRuntime>` registry so Dart and Kotlin share one exact runtime, auth session, resolver cache, and offline vault key.
- **Flutter Mobile Material Design 3 UI (`apps/flutter/lib/mobile/`)**:
  - 3-tab floating capsule navigation + swipe-to-skip Mini-Player + non-blocking OTA banner, Onboarding, `Bonjour, <Prénom>` Home, Explore/Search, 5-tab 2-column cover Library with playlist CRUD, Collection & Artist Detail (`1:1` dissolve, raw `PL...` protection), 3-tab liquid-fusing Now Playing (`Paroles · Focus · File d'attente` + conditional `Titre | Clip` strictly when `has_video_clip == true`), `TrackOverflowSheet` (`Minuteur de veille` + `Partager`), `DevicesSheet` (audio output + Connect + Listen Together, zero software volume slider), and `SettingsSheet` (`Français / English`, Last.fm, 10-band EQ, discreet `"Réinitialiser mes recommandations"`, `"Seaow Music"` strictly in `About`, zero Car Mode, zero jargon).
- **Native Android Kotlin Host (`apps/flutter/android/`)**:
  - `MainActivity` (`FlutterFragmentActivity`) + `FlutterPlatformBridge` (`MethodChannel("com.seaow.music/platform")` + 4 `EventChannel`s + `"seaow/video_clip_view"` `PlatformView`) reusing the hardened Kotlin services:
    - `SeaowMediaService` (`MediaLibraryService`) + `SeaowExoPlayerEngine` as sole `AudioFocus` owner: preserves screen-off & Home-background playback, while **`onTaskRemoved` unconditionally stops playback, releases `SeaowMediaLocks`, clears the foreground notification, and calls `stopSelf()`**.
    - `SeaowSeaoDataSource`: in-RAM `.seao` v2 64 KiB `ChaCha20-Poly1305` decryption.
    - `AndroidAuthFlow`: ephemeral isolated Google/YTM login WebView destroyed immediately on finish (zero startup WebView).
    - `AndroidBluetoothRouter`: `ExoPlayer.setPreferredAudioDevice` audio output routing.
    - `AndroidUpdateController`: background OTA download, SHA-256 + signature verification, `AndroidUpdatePolicy.canStart("available") == true`, and `PackageInstaller` confirmation recovery.
- **Legacy Android Tree (`apps/android/`)**: Kept version-aligned (`2.4.0` / `2040000`) so `apps/android/tests/run_native_tests.sh` remains green.

---

## 3. Distribution Flavors & Build/Verification

- **`direct` Flavor (Default)**: Self-hosted OTA permissions (`REQUEST_INSTALL_PACKAGES`, `UPDATE_PACKAGES_WITHOUT_USER_ACTION`), built locally via `(cd apps/flutter && flutter build apk --flavor direct --release --target-platform android-arm64)`, `zipalign -f -P 16 4`, signed locally via `seaowsign androidapk`, deployed via `tools/android/deploy_android.mjs`.
- **`store` Flavor**: Omits sideload permissions for store distribution.

```bash
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
(cd apps/flutter && flutter analyze && flutter test)
bash apps/android/tests/run_native_tests.sh
node --test tools/android/tests/*.test.cjs
```
