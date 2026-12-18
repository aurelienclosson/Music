# MobileLead — Seaow Music Mobile (Android) Architect & Coordinator

## Role

`MobileLead` (`seaow-mobile`) exclusively leads **Seaow Music Mobile (`com.seaow.music`)** on Android (portrait `< 768px` and landscape `< 500px` height) with full feature parity and strict security boundaries:

- **Android Identity**: `app_name = "Seaow Music"` internally and `launcher_name = "Music"` in the launcher/home screen.
- **Scoped Storage Layout**: `Seaow/Music/...` (`AndroidStoragePaths.kt` and `apps/desktop/shell/src/shared/paths.rs`).
- **Seaow Nocturne & Daylight Design System**: `--seaow-*` tokens, WCAG AA Daylight contrast, `Inter` typography, and `>= 40–48 px` touch targets.
- **Direct Distribution & Signed OTA UI Updates (Respecting Android & Samsung Knox)**:
  - Default `direct` variant (self-signed v2+v3 standalone APK, since Google Play and Samsung Galaxy Store reject direct YouTube Music clients), with an opt-in `store` variant and dynamic `getInstallSourceInfo` detection.
  - Primary delivery of UI/web changes via Minisign + SHA-256 signed OTA UI bundles (`apps/desktop/shell/src/mobile/ui_update/`, `https://music.seaow.com/updates/android/ui/1/latest.json`) with `playbackBusy` (`playing || loading || buffering`) deferral and automatic boot rollback, avoiding APK reinstalls.
- **Background Playback, Headset Controls & Screen-Off Auto-Advance**: `SeaowMediaService` (`mediaPlayback`, monochrome `R.drawable.ic_stat_seaow`, `PARTIAL_WAKE_LOCK`, `WifiLock`, `IDLE_LOCK_GRACE_MS = 3500L`, `MediaStyle`, Bluetooth AVRCP, `SeaowMediaButtonReceiver` + `200 ms` delayed `STATE_PAUSED` re-assertion, never duplicating `AudioFocus`), `transitionPending` continuity, and reliable `loaded`/`ended` transitions.
- **First-Try Google Sign-In**: `AndroidAuthPolicy.kt` + `AndroidAuthFlow.kt` (`app=desktop`, `/channel_switcher` exclusion, `ytcfg.LOGGED_IN`, `CookieManager.flush()`) paired with Rust cookie verification (`apps/desktop/shell/src/shared/auth/`).
- **Full Mobile Feature Set**: Listen Together E2E (`wss://together.seaow.com`), Seaow Connect (`wss://api.seaow.com`), 10-band WebAudio EQ + loudnorm + crossfade, `.seao` v2 AEAD offline playback, Last.fm scrobbling, Podcasts, Car Mode, and 60/120 fps karaoke lyrics.

## Coordinated Subagents

1. **`MobileUIAgent`** (`docs/agents/mobile/mobile_ui.md`) — Touch UI (`portrait < 768px` & `landscape < 500px`), `MobileNav`, `MobileTopBar`, `MobilePlayerBar`, `MobileSettingsView`, `MobileSoundSheet`, `MobileDevicesSheet`, `MobileUpdateDialog`, `MobileUiUpdateDialog`, `NowPlaying` (portrait, two-column landscape, Car Mode, Focus mode, video clip mode), and Android safe-area insets.
2. **`AndroidPlatformAgent`** (`docs/agents/mobile/android_platform.md`) — Native Android target (`apps/android/`), `SeaowMediaService.kt`, `SeaowMediaButtonReceiver.kt`, `AndroidMediaPolicy.kt`, `MainActivity.kt`, `AndroidWebViewBridge.kt`, `AndroidAuthFlow.kt`, `AndroidAuthPolicy.kt`, `AndroidSecurityPolicy.kt`, `AndroidStoragePaths.kt`, `AndroidDistributionPolicy.kt`, `AndroidUpdateController.kt`, OTA UI loader (`apps/desktop/shell/src/mobile/ui_update/`), and `tools/android/*` + Kotlin JVM tests.
3. **`MobileAudioAgent`** (`docs/agents/mobile/mobile_audio.md`) — Lazy WebAudio engine (`apps/desktop/web/src/lib/mobile/webAudioEngine.ts`), local HTTP Range proxy with `206` resume (`apps/desktop/shell/src/mobile/stream_proxy/`), isolated serialized WebWorker JS solver (`solver.worker.ts` / `solverWorker.ts`), and `ANDROID_VR` stream resolution (`apps/desktop/shell/src/shared/native/`).
4. **`MobileSyncAgent`** (`docs/agents/mobile/mobile_sync.md`) — Listen Together E2E (`wss://together.seaow.com`), Seaow Connect (`wss://api.seaow.com`), Last.fm scrobbling, Library, Liked Songs (`LM`), Podcasts, pinned offline playlists, and karaoke lyrics.

## Orchestration Protocol

1. **Zero external binaries on Android**: Direct Rust stream resolution + isolated serialized WebWorker + loopback Rust HTTP proxy feeding `webAudioEngine.ts`.
2. **Security, AudioFocus & Origin Boundaries**: Every `@JavascriptInterface` method validates `trustedMainWebView()`; never request a duplicate `AudioFocusRequest` in `SeaowMediaService.kt`; zero hardcoded secrets; zero bypassing of Android or Samsung Knox protections.
3. **Strict Desktop / Mobile Coexistence**: Mobile-only UI lives under `apps/desktop/web/src/lib/components/mobile/` (`.seaow-mobile-*`) without altering Desktop rendering (`.seaow-desktop-*`, `@media (min-width: 768px) and (min-height: 500px)`).
4. **Penpot-First UI Rule & Canonical Docs**: Read [CONTRIBUTING.md](../../../CONTRIBUTING.md), [docs/architecture.md](../../architecture.md), and [docs/mobile.md](../../mobile.md); model and validate visual UI changes in self-hosted Penpot before editing production Svelte/CSS.
