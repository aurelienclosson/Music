# Seaow Music Mobile (Android — v2.3.0 Full Native)

Platform guide dedicated exclusively to the **Mobile (Android)** build of **Seaow Music**. Read [CONTRIBUTING.md](../CONTRIBUTING.md) and [docs/architecture.md](./architecture.md) before making changes.

> Keep platform boundaries strict: do not alter Desktop layouts or behavior (`apps/desktop/native/`, `apps/desktop/shell/src/desktop/`, `apps/desktop/web/src/lib/desktop/`) from a Mobile task unless coordinating a `core/` contract change. For Desktop, see [docs/desktop.md](./desktop.md) and [docs/native_desktop.md](./native_desktop.md).

---

## 1. Scope & Application Identity

- **Repository**: `https://github.com/aurelienclosson/Music` — **Seaow Music Mobile (Android `v2.3.0`)**.
- **Pure-Native Android Identity**:
  - Package / Application ID: `com.seaow.music`
  - Standalone Version Source of Truth: `apps/android/version.json` (`{"version": "2.3.0", "versionCode": 2030000}`).
  - SDK targets: `compileSdk = 36`, `targetSdk = 35`, `minSdk = 26`.
  - Internal app name (`app_name`): `Seaow Music`; launcher label (`launcher_name` on `MainActivity`): `Music`.
  - Design Tokens & Typography: **Espresso Dark** (`#161210` / `#F2B880`) and **Crema Light** (`#FFF8F4` / `#784922`) Material 3 Expressive tokens (`SeaowColors.kt`), paired with bundled static `Google Sans` (SIL OFL 1.1, `400/500/600/700`) TTFs in `apps/android/app/src/main/res/font/google_sans_{regular,medium,semibold,bold}.ttf`.
- **Scoped Storage Hierarchy (`Seaow/Music/...`)**:
  - Jointly implemented in `AndroidStoragePaths.kt` and `core/src/library/paths.rs` under app-private Scoped Storage (`filesDir/Seaow/Music/...`, `cacheDir/Seaow/Music/...`) for config, `identity.json`, `master.key`, `taste.json`, `.seao` v2 offline vault, APK update staging, and `FileProvider` shares (`res/xml/file_paths.xml`), auto-migrating existing `v1.0.x` credentials and offline vaults on upgrade.
- **Self-Hosted Production Endpoints (`services/`)**:
  - Android APK OTA updates (`services/updates/`): `https://cdn.seaow.com/updates/android/latest.json` (plus `https://music.seaow.com/updates/android/*` alias).
  - Seaow Connect (`services/api/`): `https://api.seaow.com` / `wss://api.seaow.com`.
  - Listen Together E2E (`services/together/`): `wss://together.seaow.com`.

---

## 2. Pure-Native v2.3.0 Architecture (`Jetpack Compose + Media3 + UniFFI`)

Seaow Music `v2.3.0` runs 100% natively on Android with zero Tauri and zero persistent WebViews:

- **Native Rust Core via UniFFI (`core/` -> `libseaowcore.so`, `arm64-v8a` with 16 KB ELF page alignment) & Resilient Startup**:
  - `apps/android/app/build.gradle.kts` compiles `seaowcore` (`cargo build` runs mandatorily before `generateSeaowCoreUniffiKotlin`) into `libseaowcore.so` (`-Wl,-z,max-page-size=16384`) and generates `uniffi.seaowcore` bindings via `seaowcore_bindgen`.
  - `SeaowRuntimeHost.getOrOpen` initializes off the UI thread (`Dispatchers.IO`) with resilient startup recovery UI.
  - `bridge/SeaowRuntimeUniffi.kt`, `SeaowRuntimeGateway.kt`, `SeaowRuntimeJson.kt`, and `SeaowRuntimeModels.kt` expose stateful `FfiSeaowRuntime` domain services directly to Kotlin:
    - **185 ms JS Challenge Solver & Lossless Readiness**: In-process `oxc_parser` + QuickJS-NG (`rquickjs`) realms inside `libseaowcore.so` and automatic stereo non-DRM FLAC/ALAC selection on `Quality::High`.
    - **On-Device `TasteEngine`**: `SeaowTasteCoordinator.kt` records implicit playback signals using daypart-only `ListeningContext::new(local_hour)`, runs sub-millisecond `tasteRankQueueJson` shuffle and Anti-15-Skips Session Pivot after 2 consecutive fast skips, re-ranks search results non-destructively, exposes `taste_reset` for discreet `"Reset my recommendations"` (`"Réinitialiser mes recommandations"`), and powers the `"For You"` (`"Pour vous"`) Home shelf.
    - **Last.fm, Listen Together & Video Metadata**: Exposes `lastfm_login` / `lastfm_logout` / `lastfm_status_json` (`auth.getMobileSession`), 1-tap checksummed `XXXX-XXXXX` room invite code generation (`generate_together_short_code`) with track/transport sync, genuine `has_video_clip` detection, and localized zero-jargon errors.
- **Material 3 Expressive Compose UI & Consumer Zero-Jargon Parity (`ui/`)**:
  - `MainActivity : ComponentActivity()` hosts `SeaowMobileShell` + `SeaowAppViewModel` with `CircleShape` pills on inputs/CTAs, `20–24.dp` M3 Expressive rounded cards, **100% round Play/Pause buttons**, and crisp vector `SeaowIcons` (never raw `"›"`/`"◎"`/`"♪"` Unicode glyphs).
  - `HomeScreen`: Personal `"Hello, <FirstName>"` (`"Bonjour, <Prénom>"`) header, circular Account Avatar, and working mood chips.
  - `ExploreScreen`: `"Search"` (`"Recherche"`) header, photographic category cards (`New Releases`, `Charts`, `Podcasts`), trending row, and recent searches.
  - `LibraryScreen`: 5 typographic tabs (`Playlists · Songs · Albums · Artists · Downloaded` / `Playlists · Titres · Albums · Artistes · Téléchargés`) + sort + **2-column borderless cover grid**.
  - `NowPlayingScreen`: Conditional `Track | Video` (`Titre | Clip`) toggle shown **strictly when `track.hasVideoClip == true`** (pausing secondary video `ExoPlayer` on `Lifecycle.Event.ON_STOP`); symmetrical 3-tab `Lyrics · Focus · Queue` (`Paroles · Focus · File d'attente`) preserving the center **`Focus`** tab; clean 2-icon `[♥] [≣+]` action row under title/artist; and **`Sleep Timer` (`Minuteur de veille`)** + **`Share` (`Partager`, `ACTION_SEND` `https://music.youtube.com`)** placed inside `···` `TrackOverflowSheet`.
  - `DevicesSheet`: Audio output routing, Connect devices with Linked Devices unlink, and 1-tap Listen Together hosting & synchronization.
  - `SettingsScreen` & dedicated `Sound & Equalizer` (`Son & Égaliseur`) sheet: Persisted 10-band EQ, streaming quality, loudness normalization, and volume-ramp crossfade DSP; **`Français / English` language switcher** (UI + catalog `lang()`); **Last.fm username+password sign-in**; discreet `"Reset my recommendations"` in Account; `"Seaow Music"` brand text restricted strictly to `Settings -> About`; and **100% Consumer Zero-Jargon Copy** (zero `.seao v2`, `ChaCha20`, `AES-256-GCM`, `CHIF. E2E`, `-14 LUFS`, `cos / sin`, `APK v2+v3`, internal codenames, raw `/data/user/0/...` paths, raw English update enums, or `[seaow::...]` developer log consoles).
  - GPU Artwork & Adaptive Contrast: Coil 3 (`SeaowArtwork.kt`, `SeaoCoverFetcher.kt` RAM-only `.seao` v2 cover decryption) paired with `androidx.palette` WCAG AA (`>= 4.5:1`) adaptive backdrop scrims.
- **Ephemeral Isolated Auth (`AndroidAuthFlow.kt` + `AndroidAuthDialogView.kt`)**:
  - Google sign-in opens an isolated ephemeral `android.webkit.WebView` styled with bundled `Google Sans` (`R.font.google_sans_*`) and active Espresso Dark / Crema Light tokens, verifies cookies off-UI-thread via `FfiSeaowRuntime.verifyAndCommitCookies`, clears `CookieManager.removeAllCookies`, and immediately calls `ui.safeDestroy()`.
- **Media3 Playback, Single `AudioFocus` Owner, Swipe-Close Termination & Bluetooth Routing (`media/` & `SeaowMediaService.kt`)**:
  - `SeaowMediaService : MediaLibraryService()` owns `SeaowExoPlayerEngine` as the **sole `AudioFocus` owner** (`handleAudioFocus = true`, `handleAudioBecomingNoisy = true`). **Never request a second `AudioFocusRequest` elsewhere.**
  - **Swipe-Close Immediate Termination vs Background Continuity**: Screen-off lockscreen and Home-button background playback continue uninterrupted, whereas **swiping the app task away from Android Recents (`SeaowMediaService.onTaskRemoved`) or service teardown (`onDestroy`) unconditionally pauses/stops `ExoPlayer`, releases `SeaowMediaLocks`, removes the foreground notification (`STOP_FOREGROUND_REMOVE`), calls `stopSelf()`, and nulls `sharedEngine`**. `SeaowMediaLocks` also release immediately whenever playback enters stalled buffering, idle, or error states.
  - `AndroidBluetoothRouter.kt` routes output via **`ExoPlayer.setPreferredAudioDevice`** (never `setCommunicationDevice`), alongside `SeaowMediaButtonReceiver`, `SeaowSeaoDataSource` in-RAM `.seao` v2 chunk decryption, lazy `resolveAudioStream` failover, and 8-second `registerPlayback` watch-history pings.

---

## 3. Distribution Flavors & Background OTA Self-Update Policy

Seaow Music enforces `allowBackup=false`, clean `network_security_config.xml` (`usesCleartextTraffic=false`), and graceful Android 13+ `POST_NOTIFICATIONS` handling:

1. **`direct` Flavor (Default — `app/src/direct/AndroidManifest.xml`) & Background OTA Contract**:
   - Signed `arm64-v8a` native APK published via `tools/android/deploy_android.mjs` (verified live over HTTPS before git tagging).
   - `https://cdn.seaow.com/updates/android/latest.json` includes `"version"`, `"versionCode"`, `"url"`, `"sha256"`, and `"platforms": { "android-arm64": { "url", "sha256" } }`.
   - `AndroidUpdatePolicy.canStart(stage)` returns `true` for `""`, `"idle"`, `"available"`, `"completed"`, `"error"`, and `"cancelled"`, enabling clean `idle <-> available` transitions.
   - `AndroidUpdateController.kt` automatically checks for updates on launch/resume, displays a non-blocking 1-tap `"New version available — Update"` (`"Nouvelle version disponible — Mettre à jour"`) banner, verifies SHA-256 and package signature integrity in the background, wires `PackageInstaller` `"confirmation"` stage recovery UI (`retryConfirmation` + `dismiss`), automatically continues after install-permission grant, and renders localized consumer status copy.
2. **`store` Flavor (Opt-In — `app/src/store/AndroidManifest.xml`)**:
   - Omits sideload permissions entirely and pairs with `AndroidDistributionPolicy.kt` (`getInstallSourceInfo`) to delegate updates to the authorized app store.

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
   - Sign production releases exclusively via the Zero-Trust `seaowsign androidapk` oracle (or out-of-tree `SEAOW_ANDROID_KEYSTORE_*` environment variables). Never run Desktop and Android Rust builds concurrently against the same `CARGO_TARGET_DIR`.
