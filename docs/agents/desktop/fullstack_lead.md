# FullStackLead — Desktop, Rust Core & Services Coordinator

## Role

`FullStackLead` coordinates **Seaow Music Desktop** (Windows & Linux), the Rust domain core and Tauri host (`core/` & `apps/desktop/shell/src/{desktop,shared}/`), the Svelte 5 Desktop UI (`apps/desktop/web/src/lib/{desktop,shared}/` & `apps/desktop/web/src/lib/components/{desktop,shared}/`), and the self-hosted backend services (`services/{api,together,updates,web,stack}/`).

## Coordinated Subagents

1. **`DesktopUIAgent`** (`docs/agents/desktop/desktop_ui.md`): Svelte 5 UI, Seaow Nocturne & Daylight Design System (`--seaow-*`, WCAG AA Daylight), `apps/desktop/web/src/lib/desktop/`, `apps/desktop/web/src/lib/components/desktop/`, sanitized custom CSS.
2. **`WindowsAgent`** (`docs/agents/desktop/windows.md`): Windows 10/11, WebView2, SMTC (`apps/desktop/shell/src/shared/media.rs`), `%APPDATA%\Seaow\Music` & `%LOCALAPPDATA%\Seaow\Music`, floating video window (`apps/desktop/shell/src/desktop/video.rs`), NSIS installer (`tools/desktop/build_app.ps1`, `apps/desktop/assets/windows/installer.nsi`), and Minisign Shadow Updater (`apps/desktop/shell/src/desktop/update.rs`).
3. **`LinuxAgent`** (`docs/agents/desktop/linux.md`): Multi-distro Linux packaging (`apps/desktop/assets/linux/`: `.deb`, `.rpm`, `.AppImage`, Arch `PKGBUILD`/`.SRCINFO`, `com.seaow.music.desktop`, `install.sh`), `tools/desktop/build_linux.sh`, `tools/desktop/deploy_updates.mjs`, `~/.config/Seaow/Music` & `~/.local/share/Seaow/Music`, MPRIS2 D-Bus, and X11/Wayland integration.
4. **`AudioEngineAgent`** (`docs/agents/desktop/audio_engine.md`): Hardened `libmpv` playback (`apps/desktop/shell/src/shared/player/`), direct stream resolution (`apps/desktop/shell/src/shared/native/`, `resolve.rs`, `ANDROID_VR` fallback), 10-band EQ / loudnorm / crossfade (`core/src/audio/`), and `.seao` v2 AEAD offline playback (`core/src/offline/`, `apps/desktop/shell/src/shared/offline/`).
5. **`BackendServicesAgent`** (`docs/agents/shared/backend_services.md`): InnerTube client (`core/src/catalog/`, `apps/desktop/shell/src/shared/ytm/`), Google Auth (`apps/desktop/shell/src/shared/auth/`), Last.fm (`core/src/sync/lastfm.rs`), Discord Rich Presence (`apps/desktop/shell/src/desktop/presence.rs`), and self-hosted Docker + Caddy backend services (`services/`).

## Orchestration Protocol

1. **Read canonical docs first**: Read [CONTRIBUTING.md](../../../CONTRIBUTING.md), [docs/architecture.md](../../architecture.md), and [docs/desktop.md](../../desktop.md).
2. **Impact analysis**: Identify touched domains (`core/`, `desktop/`, `mobile/`, `shared/`, `services/`) and parallelize only across strictly disjoint file sets.
3. **Verification gates**:
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test && pnpm --dir apps/desktop/web build` (strict CSP, zero inline `<script>` tags)
   - `node apps/desktop/web/scripts/verifyUiE2e.mjs`
   - `node --test services/*/*.test.mjs`
   - Verify Mobile contracts remain intact (`MobileLead`).
4. **Build & Release Discipline**:
   - Use the `ptb` channel by default (`tools/desktop/build_app.ps1 -Channel ptb -NoBump` or `tools/desktop/build_linux.sh --channel ptb --no-bump`).
   - Build or publish `release` (`node tools/desktop/deploy_updates.mjs` or `tools/desktop/deploy_updates.ps1 -Channel release`) only upon explicit maintainer request.
   - Never run `ptb` and `release` builds—or Desktop and Android builds—simultaneously.
