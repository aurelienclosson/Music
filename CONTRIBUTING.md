# Contributing to Seaow Music (Humans & LLMs)

Welcome to **Seaow Music** (`https://github.com/aurelienclosson/Music`), an independent, cross-platform native music player created and maintained by **Aurélien Closson** under the **Seaow** brand (**Seaow** = brand, **Music** = product).

This document is the **single calibration reference** for both **human contributors** and **LLM / AI coding agents**. Every contribution—whether written by a person or assisted by an AI model—must follow these architecture, naming, design, security, and licensing rules without exception.

---

## 1. License, Attribution & Brand Boundaries

- **Code License**: [PolyForm Noncommercial License 1.0.0](./LICENSE).
  - Personal, educational, research, and noncommercial use/modification is welcome.
  - **Commercial use or monetization is prohibited** without explicit written permission from Aurélien Closson.
- **Mandatory Attribution**: Preserve [NOTICE](./NOTICE) and its `Required Notice:` line in all copies and derivative works.
- **Brand Protection**: See [TRADEMARK.md](./TRADEMARK.md). Forks must rebrand their app name, package ID, and icon while crediting the original project.
- **Contribution Terms**: By opening a pull request, you agree that your contribution is licensed under the repository's [LICENSE](./LICENSE) and that the project author retains the right to maintain and distribute it under the project's licensing terms.

---

## 2. Repository Architecture & Naming Convention

### Strict Naming Rules
- **No hyphens (`-`) and no spaces (` `)** in directory names, module names, and code/doc filenames (framework-mandated files such as `package.json`, `Cargo.toml`, `+page.svelte`, `pnpm-lock.yaml`, and Android `mipmap-*` qualifiers are the only exceptions).
- Prefer short, single-word, lowercase folder names reflecting clear ownership (`core`, `apps`, `desktop`, `android`, `services`, `tools`, `tests`, `docs`).
- Ecosystem casing must stay uniform across the entire repository:
  - **Rust (`core/`, `apps/desktop/native/`, `apps/desktop/shell/`), tooling (`tools/`) and docs (`docs/`)**: `snake_case` (e.g., `seao_stream.rs`, `detail_table.rs`, `native_desktop.md`, `deploy_updates.mjs`).
  - **TypeScript / ESM modules (`apps/desktop/web/`, `services/`)**: `camelCase` (`webAudioDeck.ts`, `frMobile.ts`, `connectProtocol.ts`).
  - **Kotlin classes & Svelte components**: `PascalCase` (`SeaowMobileShell.kt`, `AndroidBluetoothRouter.kt`, `DesktopEditorialCard.svelte`).
- **Seaow** is the brand; **Music** is the product (`com.seaow.music`).

### Monorepo Structure (v2.3.0 Full Native Multi-Platform Architecture)

```text
Music/
├── core/                              # Pure Rust shared domain core (seaowcore + UniFFI)
│   ├── src/
│   │   ├── audio/                     # 10-band EQ, loudness normalization, volume-ramp crossfade, quality models
│   │   ├── auth/                      # 1-click Google Sign-In, SAPISIDHASH, v1.0.x identity/master.key migration
│   │   ├── catalog/ & ytm/            # InnerTube models/parsers, YtmClient, synced lyrics, genuine has_video_clip
│   │   ├── resolver/                  # In-process oxc_parser + QuickJS-NG (rquickjs) 185 ms solver, FLAC/ALAC
│   │   ├── taste/                     # On-device TasteEngine (daypart ListeningContext, taste_reset, search rerank)
│   │   ├── offline/                   # Authenticated .seao v2 ChaCha20-Poly1305 vault & OfflineManager
│   │   ├── connect/ & sync/           # Connect WS, TogetherRoomSession (XXXX-XXXXX codes), Last.fm MobileSession
│   │   ├── library/                   # Single-banner Seaow/Music paths & 0600/0700 secure FS helpers
│   │   ├── runtime.rs                 # Unified SeaowRuntime facade
│   │   └── ffi/                       # Stateful UniFFI FfiSeaowRuntime bindings (Kotlin / Swift)
│   └── Cargo.toml
│
├── apps/
│   ├── desktop/                       # Windows & Linux Desktop
│   │   ├── native/                    # Production 1-process Rust iced 0.13 + wgpu + libmpv app (seaow-music.exe)
│   │   ├── web/                       # Pre-WebView SvelteKit UX & Espresso/Crema design-token reference
│   │   ├── shell/                     # Legacy Cargo workspace / manifest_verifier regression shim
│   │   └── assets/                    # Desktop icons, fonts & native installer staging
│   │
│   └── android/                       # Production pure-native Android app (Kotlin + Jetpack Compose + Media3)
│       ├── app/src/main/
│       │   ├── kotlin/com/seaow/music/
│       │   │   ├── ui/                # Compose Material 3 Expressive screens & sheets
│       │   │   ├── theme/             # Espresso Dark (#161210/#F2B880) & Crema Light (#FFF8F4/#784922) + Google Sans
│       │   │   ├── media/             # SeaowMediaService (ExoPlayer, swipe-close stop, Bluetooth routing)
│       │   │   └── bridge/            # Off-UI-thread UniFFI FfiSeaowRuntime gateway
│       │   └── res/
│       ├── tests/                     # Native Android contract & unit test runner (run_native_tests.sh)
│       ├── version.json               # Standalone Android version & versionCode source of truth
│       └── build.gradle.kts
│
├── services/                          # Self-hosted backend services (api, together, updates, web, stack)
├── tools/                             # Native packaging, verification & live CDN deployers (desktop, android, shared)
├── docs/                              # Architecture & platform specifications (architecture, desktop, native_desktop, mobile)
└── Cargo.toml                         # Root Rust workspace unifying core, apps/desktop/native & legacy apps/desktop/shell
```

### Code Craft & Modularity Standards
- **Strict file size budget**: Every modified or newly created project file must stay **`<= 700` lines** (`wc -l`). Refactor into cohesive domain submodules before reaching 700 lines.
- **Cohesive modularization**: Split modules by real domain responsibility behind clean facades (`mod.rs` in Rust, focused collaborators in Kotlin, typed barrels/submodules in TypeScript/Svelte).
- **Module doc headers & 100% English engineering surface**: Every code file starts with a concise English header (`//!`, KDoc, JSDoc). All code, identifiers, comments, documentation (`docs/`), and Conventional Commits must be 100% English (only localized user-facing UI tables such as `i18n_fr.rs`, Android French strings, and `i18n/fr.ts` use French).
- **Zero dead code & zero test weakening**: Delete replaced implementations and obsolete helpers immediately; never weaken, skip, or hardcode test assertions.

### Platform Boundary Rules
- Keep platform-specific UI and OS bridges strictly separated between `apps/desktop/native/`, `apps/android/`, shared `core/`, and pre-WebView reference `apps/desktop/web/`.
- Do not introduce new root-level directories, hyphenated directory names, or space-separated paths.

---

## 3. Calibration Protocol for LLMs & AI Coding Agents

1. **Read before editing**: Always inspect existing files and [docs/architecture.md](./docs/architecture.md), [docs/desktop.md](./docs/desktop.md), [docs/native_desktop.md](./docs/native_desktop.md), and [docs/mobile.md](./docs/mobile.md) before modifying code.
2. **Penpot-First UI Workflow**:
   - Match approved self-hosted Penpot designs (`Seaow Music · Desktop UI` and `Seaow Music · Mobile UI`).
   - Maintain strict parity between **Espresso Dark** (`#161210` surface / `#F2B880` primary) and **Crema Light** (`#FFF8F4` surface / `#784922` primary, WCAG AA contrast) tokens — never hardcode legacy crimson/zinc hexes.
3. **Design & Strict Consumer Zero-Jargon Invariants (Non-Negotiable)**:
   - **Minimalist premium craft & brand restraint**: Zero `"Seaow"` or `"Seaow Music"` text in main chrome (restricted strictly to `Settings -> About`).
   - **Typography**: Bundled `Google Sans` (SIL OFL 1.1, `400/500/600/700`) across Desktop, Android, and Penpot.
   - **Material 3 Expressive Rounded Geometry**: `CircleShape` pills, **100% round Play/Pause buttons** (never morphing to squares), crisp rounded covers/banners (`2×` Lanczos3 analytical-SDF masks + `256×256` `f32`+IGN-dithered Sanctuary aura & 2D-feathered `75%` stage on Desktop), borderless centered auto-scrolling lyrics (`• • •` instrumental dots), hover-only frosted card Play buttons, and multi-column Library grids (2-column cover grids on Mobile).
   - **Strict Consumer Zero-Jargon UX Policy**: Never expose technical, cryptographic, codec, internal codename, or diagnostic identifiers (`.seao v2`, `ChaCha20-Poly1305`, `AES-256-GCM`, `Minisign`, `-14 LUFS`, `cos/sin`, `lavfi`, `rquickjs`, manual cookie/`authuser` import forms, raw filesystem paths, raw state-machine enums, or developer log consoles) anywhere in French/English UI or Penpot boards. Provide `Français / English` localization, 1-click Google Sign-In, Last.fm username+password sign-in, and discreet `"Reset my recommendations"` (`"Réinitialiser mes recommandations"`).
   - **Zero AI UI & Zero User API Key Inputs**: Never add AI badges/chat widgets or user-supplied API key fields.
   - **Unified Iconography & Player Modes**:
     - Completed offline download (`download-done`), playlist membership (`playlist-done` vs `list-plus`), uniform track actions `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]`.
     - Mobile: conditional `Track | Video` (`Titre | Clip`) shown strictly when `has_video_clip == true`, symmetrical 3-tab `Lyrics · Focus · Queue` (`Focus` centered), and `Sleep Timer` + `Share` inside `···` overflow.
     - Desktop: pure audio 2-tab `Lyrics · Queue` (no video/clip toggle, no `Focus` mode, no `Sleep Timer`).
4. **Platform, Lifecycle, Self-Updater & Security Invariants**:
   - **Desktop**: Canonical `seaow-music.exe` (`seaow-music-linux-x86_64` / `SeaowMusic_latest_x86_64.deb` on Linux), strict `Seaow/<channel>` confinement, default `close_to_tray: false` (`✕` quits cleanly; optional native system tray icon), confined single-instance wakeup IPC (`instance.lock` + `wakeup.signal`), and streaming background self-updater (`10s`/`15s`/`300s` timeouts, dropping `SingleInstanceGuard` before 1-click restart).
   - **Android**: Sole `AudioFocus` owner in `SeaowMediaService`, immediate playback stop and foreground notification dismissal on task swipe-close (`onTaskRemoved`) while preserving lockscreen & Home-background playback, `ExoPlayer.setPreferredAudioDevice` Bluetooth routing, and background OTA self-updater (`AndroidUpdatePolicy.canStart` supporting `""`, `"idle"`, `"available"`, `"completed"`, `"error"`, `"cancelled"`, `"versionCode"` in `latest.json`, `PackageInstaller` confirmation recovery).
   - **Cryptography & Web CSP**: Preserve `.seao` v2 RAM-only decryption, Listen Together `AES-256-GCM` E2E, Minisign + SHA-256 update verification, and reference web `script-src 'self'` CSP (zero inline `<script>` tags).

---

## 4. Security & Zero-Secret Hygiene

- **Zero secrets in Git**: Never commit `.env` files, signing keys (`.jks`, `.keystore`, `.key`, `.pfx`, `.pem`, `.p12`), API tokens, private keys, or personal/operator server IPs.
- Operator signing keys live strictly outside this repository and are accessed solely via the Zero-Trust `seaowsign` oracle (`desktop`, `androidapk`, `discordid`) or out-of-tree environment variables.
- Report security vulnerabilities privately to the maintainer rather than opening a public issue.

---

## 5. Git Workflow, Verification & Signed Releases

1. **SSH-Signed Conventional Commits**: Sign commits with SSH (`gpg.format = ssh`, `commit.gpgsign = true`) using clear English Conventional Commits (`feat(core): ...`, `fix(android): ...`, `fix(desktop): ...`, `docs: ...`).
2. **Required Checks Before Merging or Tagging** (all must exit `0` with **0 warnings / 0 failures**):
   - Rust & Windows Cross-Check: `TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings`, `TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace`, and `cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc`
   - Desktop Packaging: `node --test tools/desktop/tests/native_packaging.test.mjs`
   - Android Native & Packaging: `bash apps/android/tests/run_native_tests.sh` and `node --test tools/android/tests/*.test.cjs`
   - Reference Web UI: `pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test && pnpm --dir apps/desktop/web build` (0 inline `<script>` in `apps/desktop/web/build/index.html`)
   - Backend Services: `node --test services/api/*.test.mjs services/together/*.test.mjs services/updates/*.test.mjs`
   - Hygiene Gates: `<= 700` lines/file across all touched files, zero consumer jargon, zero hyphens/spaces in module paths, and zero secrets/private IPs.
3. **Production Release Ordering**: Every production release (`vX.Y.Z`) is signed via `seaowsign`, deployed live via `tools/desktop/deploy_updates.mjs` and `tools/android/deploy_android.mjs` (verified over HTTPS on `cdn.seaow.com` / `music.seaow.com` **before** pushing SSH-signed tag `vX.Y.Z`), and mirrored to GitHub Releases (`publish_github_release.yml`) attaching `.exe`, `.apk`, `.deb`, and `SHA256SUMS.txt`.

---

## 6. Questions & Proposals

For major architectural changes, new UI screens, or structural migrations, open an issue or concise design proposal describing the **problem**, **target structure**, and **trade-offs** before writing large amounts of code.
