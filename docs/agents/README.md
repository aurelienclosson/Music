# Seaow Music Multi-Agent Architecture

This directory defines the specialized agent roles for developing, hardening, maintaining, and deploying **Seaow Music** across **Windows**, **Linux**, **Android**, and the self-hosted **`seaow.com` backend services**, with strict separation between **`desktop/`**, **`mobile/`**, and **`shared/`** (`core/`).

This index documents durable ownership boundaries. Read [CONTRIBUTING.md](../../CONTRIBUTING.md) and [docs/architecture.md](../architecture.md) first, then consult [docs/desktop.md](../desktop.md) or [docs/mobile.md](../mobile.md) for platform-specific details.

---

## Team Overview

```text
                       ┌────────────────────────────────────┐
                       │         Primary Coordinator        │
                       └───────────┬────────────┬───────────┘
                                   │            │
              ┌────────────────────┘            └────────────────────┐
              ▼                                                      ▼
┌───────────────────────────────────┐                  ┌───────────────────────────────────┐
│          FullStackLead            │                  │             MobileLead            │
│   (Desktop, Rust Core & Services) │                  │   (Seaow Music Mobile — Android)  │
└─────────────────┬─────────────────┘                  └─────────────────┬─────────────────┘
                  │                                                      │
   ┌──────────────┼──────────────┐                        ┌──────────────┼──────────────┐
   ├─► DesktopUIAgent            │                        ├─► MobileUIAgent             │
   ├─► WindowsAgent              │                        ├─► AndroidPlatformAgent      │
   ├─► LinuxAgent                │                        ├─► MobileAudioAgent          │
   ├─► AudioEngineAgent          │                        └─► MobileSyncAgent           │
   └─► BackendServicesAgent ◄────┴───────────────────────── (Shared: core/ & services/)
```

---

## 1. Desktop Track (`docs/agents/desktop/`) — `FullStackLead`

- Charter: [`desktop/fullstack_lead.md`](./desktop/fullstack_lead.md)
- Skill: `seaow-fullstack-lead` (`.agents/skills/seaow-fullstack-lead/SKILL.md`)

| Subagent | Charter | Technical Scope |
| :--- | :--- | :--- |
| **`DesktopUIAgent`** | [`desktop/desktop_ui.md`](./desktop/desktop_ui.md) | Svelte 5 (`@media (min-width: 768px) and (min-height: 500px)`), proprietary **Seaow Nocturne & Daylight** Design System (`--seaow-*`, WCAG AA), `apps/desktop/web/src/lib/desktop/`, `apps/desktop/web/src/lib/components/desktop/`. |
| **`WindowsAgent`** | [`desktop/windows.md`](./desktop/windows.md) | Windows 10/11, WebView2, SMTC (`apps/desktop/shell/src/shared/media.rs`), `%APPDATA%\Seaow\Music` & `%LOCALAPPDATA%\Seaow\Music`, floating video window (`apps/desktop/shell/src/desktop/video.rs`), NSIS installer (`tools/desktop/build_app.ps1`, `apps/desktop/assets/windows/installer.nsi`), Minisign Shadow Updater (`apps/desktop/shell/src/desktop/update.rs`). |
| **`LinuxAgent`** | [`desktop/linux.md`](./desktop/linux.md) | Multi-distro Linux packaging (`apps/desktop/assets/linux/`: `.deb`, `.rpm`, `.AppImage`, Arch `PKGBUILD`/`.SRCINFO`, `com.seaow.music.desktop`, `install.sh`), `tools/desktop/build_linux.sh`, `tools/desktop/deploy_updates.mjs`, `~/.config/Seaow/Music` & `~/.local/share/Seaow/Music`, MPRIS2 D-Bus, X11/Wayland, WebKitGTK. |
| **`AudioEngineAgent`** | [`desktop/audio_engine.md`](./desktop/audio_engine.md) | Hardened `libmpv` playback (`apps/desktop/shell/src/shared/player/`), direct InnerTube stream resolution (`apps/desktop/shell/src/shared/native/`, `resolve.rs`, `ANDROID_VR` fallback), 10-band EQ / loudnorm / crossfade (`core/src/audio/`), and encrypted `.seao` v2 offline storage (`core/src/offline/`, `apps/desktop/shell/src/shared/offline/`). |

---

## 2. Mobile Track (`docs/agents/mobile/`) — `MobileLead`

- Charter: [`mobile/mobile_lead.md`](./mobile/mobile_lead.md)
- Skill: `seaow-mobile-lead` (`.agents/skills/seaow-mobile-lead/SKILL.md`)

| Subagent | Charter | Technical Scope |
| :--- | :--- | :--- |
| **`MobileUIAgent`** | [`mobile/mobile_ui.md`](./mobile/mobile_ui.md) | Touch UI for **Seaow Nocturne & Daylight** (portrait `< 768px` & landscape `< 500px` height), `apps/desktop/web/src/lib/components/mobile/`, full-screen `NowPlaying.svelte` (portrait, two-column landscape, Car Mode, Focus mode), `>= 40px` touch targets, Android safe-area insets. |
| **`AndroidPlatformAgent`** | [`mobile/android_platform.md`](./mobile/android_platform.md) | Android layer (`com.seaow.music`, `apps/android/`), `SeaowMediaService.kt` + `SeaowMediaButtonReceiver.kt` + `AndroidMediaPolicy.kt` (no duplicate `AudioFocus`), `MainActivity.kt` + `AndroidAuthPolicy.kt` + `AndroidSecurityPolicy.kt`, `AndroidDistributionPolicy.kt` (`direct` vs `store`), `AndroidStoragePaths.kt` (`Seaow/Music/...`), signed OTA UI loader (`apps/desktop/shell/src/mobile/ui_update/`), `tools/android/`, and Kotlin JVM tests (`apps/android/tests/`). |
| **`MobileAudioAgent`** | [`mobile/mobile_audio.md`](./mobile/mobile_audio.md) | Zero-external-binary mobile audio pipeline: loopback HTTP `206` Range proxy (`apps/desktop/shell/src/mobile/stream_proxy/`), serialized WebWorker JS solver (`solver.worker.ts` / `solverWorker.ts`) + `ANDROID_VR`-first resolution (`apps/desktop/shell/src/shared/native/`), lazy dual-deck WebAudio DSP (`apps/desktop/web/src/lib/mobile/webAudioEngine.ts`), and RAM-only `.seao` v2 streaming. |
| **`MobileSyncAgent`** | [`mobile/mobile_sync.md`](./mobile/mobile_sync.md) | Mobile synchronization (`apps/desktop/web/src/lib/shared/`): Listen Together E2E (`wss://together.seaow.com`), Seaow Connect (`wss://api.seaow.com`), Last.fm scrobbling with bounded retry queue, Library / Liked Songs (`LM`) / Podcasts / pinned offline playlists / synchronized karaoke lyrics (`LyricsView.svelte`). |

---

## 3. Shared Track (`docs/agents/shared/`) — `BackendServicesAgent`

| Subagent | Charter | Technical Scope |
| :--- | :--- | :--- |
| **`BackendServicesAgent`** | [`shared/backend_services.md`](./shared/backend_services.md) | YouTube Music InnerTube client (`core/src/catalog/`, `apps/desktop/shell/src/shared/ytm/`), Google Auth & in-memory mobile verification (`apps/desktop/shell/src/shared/auth/`), Last.fm (`core/src/sync/lastfm.rs`), Discord Rich Presence (`apps/desktop/shell/src/desktop/presence.rs`), and self-hosted Docker + Caddy backend services (`services/{api,together,updates,web,stack}/`). |

---

## 4. Unified Monorepo Map

- **Pure Rust Core (`core/src/`)**: `audio/`, `catalog/{model.rs,parse/}`, `connect/`, `library/{fs_secure.rs,paths.rs}`, `offline/seao.rs`, `sync/lastfm.rs`, `ffi/`.
- **Tauri Host Shell (`apps/desktop/shell/src/`)**:
  - `desktop/`: `account_service.{rs,js}`, `mini.rs`, `presence.rs`, `preview.rs`, `startup.rs`, `tray.rs`, `update.rs`, `video.rs`.
  - `mobile/`: `mod.rs`, `security.rs`, `stream_proxy/`, `update.rs`, `ui_update/`.
  - `shared/`: `audio.rs`, `auth/`, `diagnostics.rs`, `fs_secure.rs`, `lastfm.rs`, `media.rs`, `native/`, `offline/`, `paths.rs`, `player/`, `resolve.rs`, `settings.rs`, `ytm/`.
  - `bin/`: `manifest_verifier.rs`.
- **Web Frontend (`apps/desktop/web/`)**:
  - `src/lib/design/tokens.css`, `src/lib/{desktop,mobile,shared}/`, `src/lib/components/{desktop,mobile,shared}/`, `src/routes/`.
  - `scripts/`: `externalizeInlineScripts.{mjs,d.ts}`, `verifyUiE2e.mjs`, `verifyMobileRedesignE2e.mjs`.
  - `tests/`: Unit & cross-domain regression suites (`*.test.mjs`).
- **Desktop Assets (`apps/desktop/assets/`)**: `windows/installer.nsi`, `linux/{install.sh,com.seaow.music.desktop,Dockerfile.builder,run_builder.sh,arch/{PKGBUILD,.SRCINFO}}`, `store/`.
- **Android Layer (`apps/android/`)**: `app/src/main/{AndroidManifest.xml,kotlin/com/seaow/music/,res/}`, `app/src/{direct,store}/AndroidManifest.xml`, `tests/run_native_tests.{sh,ps1}`, `ui_update_public_key.txt`, `Dockerfile.builder`, `run_builder.sh`.
- **Automation Tools (`tools/`)**: `desktop/`, `android/` (+ `tests/`), `shared/{deploy_server.ps1,publish_updates_ssh.mjs}`.
- **Self-Hosted Backend (`services/`)**: `api/{db,connectHub,routes,server}.mjs`, `together/`, `updates/`, `web/`, `stack/{compose.yaml,Caddyfile}`, `deployment/`.

---

## 5. Common Rules for All Agents

1. **Read before editing**: Read [CONTRIBUTING.md](../../CONTRIBUTING.md), [docs/architecture.md](../architecture.md), and the target platform guide before modifying code.
2. **Security & integrity**: Zero hardcoded secrets, IPs, or operator credentials; strict CSP `script-src 'self'` with zero inline `<script>` tags; mandatory origin validation on native bridges and WebSockets; `.seao` v2 AEAD encryption with atomic purge on logout; zero bypassing of Android / Samsung Knox protections.
3. **Mandatory verification**:
   ```bash
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test && pnpm --dir apps/desktop/web build
   node --test services/*/*.test.mjs
   node --test tools/android/tests/*.test.cjs
   bash apps/android/tests/run_native_tests.sh
   ```
