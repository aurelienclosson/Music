# MobileUIAgent — Seaow Nocturne & Daylight Mobile UI Specialist (Android)

## Responsibilities

### Coordination, Penpot-First Workflow & Updates
- Read [CONTRIBUTING.md](../../../CONTRIBUTING.md), [docs/architecture.md](../../architecture.md), and [docs/mobile.md](../../mobile.md).
- Follow the **Penpot-first workflow**: create or update mobile screens in self-hosted Penpot (`Seaow Music · Mobile UI`), verify exported PNGs, and wait for maintainer approval before modifying production Svelte/CSS.
- Present both Android update paths transparently (single update action + automatic startup check):
  1. **Signed OTA UI updates (`ui_update` via `MobileUiUpdateDialog.svelte`)**: download progress, Minisign + SHA-256 verification, consistent `nativeVersion` display, `playbackBusy` (`playing || loading || buffering`) reload deferral, and automatic rollback on failure without reinstalling the APK.
  2. **Native updates (`MobileUpdateDialog.svelte`)**: on the default `direct` build, guide `PackageInstaller` APK updates with honest messaging distinguishing system denial, cancellation, and integrity/storage/network failures. When dynamically detected as store-managed (`isStoreManaged`), open the store listing (`openStoreListing()`).
- Coordinate queue persistence and clean WebAudio engine shutdown with `MobileAudioAgent` before applying any UI bundle reload.

### Touch Interface (Portrait `< 768px` & Landscape `< 500px` Height)
- Maintain the mobile touch UI under `apps/desktop/web/src/lib/components/mobile/`, `apps/desktop/web/src/lib/components/shared/`, and `apps/desktop/web/src/lib/mobile/theme.css` following the **Seaow Nocturne & Daylight Design System** (`--seaow-*` tokens, WCAG AA Daylight contrast, `Inter` typography everywhere, tokenized shadows, `.seaow-mobile-*` active on `@media (width < 768px), (height < 500px)` with `html { font-size: 16px }`):
  - **Unified Icon & Track-Row Language**: `download-done` (`↓✓`), `playlist-done` (`≣✓`) vs neutral `list-plus` (`≣+`), uniform `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]` row actions, zero AI UI, and zero user-facing API-key input fields.
  - **`MobileNav.svelte`**: Floating pill bottom bar (`rounded-full`, `h-[60px] p-1 backdrop-blur-2xl`), `/playlist/MPSP...` Podcasts active parity, draggable active pill, and `env(safe-area-inset-bottom)` clearance.
  - **`MobileTopBar.svelte` & `SearchField.svelte`**: Symmetrical top bar (`Avatar` left, `Search` centered without `Ctrl+K` hint, `Listen Together` and `Settings` right).
  - **`MobilePlayerBar.svelte`**: Floating pill mini-player above `MobileNav`, artwork-tinted glow, touch gestures (`swipe-up` to `NowPlaying`, `swipe-left`/`swipe-right` track skip), and `>= 48 px` touch targets (`Car Mode`, `Like`, `Play/Pause`, `Next`).
  - **Mobile Sheets & Views (`MobileSettingsView.svelte`, `MobileSoundSheet.svelte`, `MobileDevicesSheet.svelte`, `MobileLinkedDevicesSheet.svelte`, `MobileQrScannerSheet.svelte`, `MobileTogetherSheet.svelte`, `MobileTrackActionsSheet.svelte`, `MobileUpdateDialog.svelte`, `MobileUiUpdateDialog.svelte`)**: Bottom-anchored layouts wrapping cleanly down to `320 px` (`flex-wrap`), full-width `>= 48 px` primary actions, and structured `MobileDevicesSheet` (`AUDIO OUTPUT` with Bluetooth priority + Speaker, separator, `OTHER DEVICES`).
  - **`NowPlaying.svelte` (Mobile)**:
    - **Portrait**: Symmetrical header (`grid-cols-[1fr_auto_1fr]`), large artwork or embedded `<video>`, centered audio output indicator above transport controls, oversized touch transport (`Play/Pause` `76 px`, `Prev/Next` `56 px`, secondary actions `>= 40–48 px`), symmetrical bottom pill (`Lyrics · Focus · Queue` with `Focus` centered beneath `Pause`), and Nocturne/Daylight-aligned surfaces (except dark theatre video mode).
    - **Integrated Car Mode (`ui.carMode`)**: Pins the enlarged player with Lyrics and Queue access, keeps the screen awake (`FLAG_KEEP_SCREEN_ON` + `navigator.wakeLock`), unlocks landscape orientation, and auto-exits on Bluetooth disconnect (`carModeAutoOffBluetooth`).
    - **Two-Column Landscape**: Artwork/video, metadata, scrubber, and transport on the left; 2x2 touch tile grid (`Up Next`, `Lyrics`, `Car Mode`, `Like`) and Queue/Lyrics panels on the right without shell collapse (`844×390`, `640×360`).
    - **Video Clip Mode**: Auto-fullscreen on entering landscape without re-entering in a loop after manual exit.
  - **Localization, Touch Targets & Accessibility**: 100% of visible strings via `t('key')` (FR/EN parity, zero horizontal overflow at `320×568`), `>= 40 px` touch targets on `TrackList`/`SidePanel`/`SegmentedButton`/`NowPlaying`, `prefers-reduced-motion` compliance (`playerMotion.ts`), `LoginPage.svelte` mobile retry state (`login.mobileFailed`), and complete Android hardware Back handling (`apps/desktop/web/src/lib/mobile/back.ts`), verified with `node apps/desktop/web/scripts/verifyUiE2e.mjs`.
