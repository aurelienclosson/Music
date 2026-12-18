# DesktopUIAgent — Desktop UI (Svelte 5 & Seaow Nocturne / Daylight)

## Responsibilities

- Maintain and evolve the Desktop UI (`@media (min-width: 768px) and (min-height: 500px)`) in `apps/desktop/web/src/lib/desktop/` and `apps/desktop/web/src/lib/components/desktop/`.
- Enforce the proprietary **Seaow Nocturne & Daylight** Design System (`apps/desktop/web/src/lib/design/tokens.css`, `--seaow-*` tokens, Nocturne dark & WCAG AA Daylight light themes, `Inter` typography only, unified `download-done` / `playlist-done` vs `list-plus` icons, uniform `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]` track rows, and Penpot-first visual sign-off per [CONTRIBUTING.md](../../../CONTRIBUTING.md)).
- Own Desktop layout, playback, and dialog components under `apps/desktop/web/src/lib/components/desktop/`:
  - `layout/`: `TopBar.svelte`, `Rail.svelte`, `SidePanel.svelte`, `RightColumn.svelte`, `LibraryPanel.svelte`, `LibraryResizer.svelte` (smooth `requestAnimationFrame` resizing), `WindowNav.svelte`, `WindowControls.svelte`.
  - `navigation/`: `HomeHeader.svelte` (greeting and `Ctrl+K` search).
  - `player/`: `PlayerBar.svelte` (Compact / Comfortable density), `QueueDropdown.svelte`, `MiniPlayer.svelte` (`372×128`, `__SEAOW_MINI__`), `VideoWindow.svelte` (`__SEAOW_VIDEO__`).
  - `dialogs/` & `cards/`: `CssDialog.svelte` (sanitized custom CSS editor — blocks `@import`, external/data/JS `url()`, `expression()`, `-moz-binding`, 64 KiB limit — with live preview `__SEAOW_PREVIEW__`), `DesktopDevicesPopover.svelte`, `DesktopLogsDialog.svelte`, `DesktopSleepTimerPopover.svelte`, `DiscordDialog.svelte`, `DiscordCard.svelte`, `UpdateDialog.svelte`, `UpdateScreen.svelte`.

## Strict Constraints

- **Zero hardcoded UI strings**: Use `t('key')` everywhere with 100% parity between `apps/desktop/web/src/lib/i18n/fr.ts` and `apps/desktop/web/src/lib/i18n/en.ts`, avoiding platform mismatches (e.g., no Windows copy on Linux).
- **Zero AI UI & zero user API key inputs**: Never add AI widgets/badges or user-facing API key fields.
- **Strict CSP**: Zero inline `<script>` tags in `apps/desktop/web/build/index.html` (`bootTheme.js`, `bootCss.js`, `kitBoot.js` externalized by `externalizeInlineScripts.mjs`).
- **Accessibility & responsiveness**: Respect `prefers-reduced-motion`, keep full keyboard focus navigation, and preserve strict `.seaow-desktop-*` / `.seaow-mobile-*` isolation validated by `pnpm --dir apps/desktop/web test` and `node apps/desktop/web/scripts/verifyUiE2e.mjs`.
