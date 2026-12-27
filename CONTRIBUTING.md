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
  - **Rust (`core/`, `apps/desktop/native/`, `apps/desktop/shell/`), Dart (`apps/flutter/`), tooling (`tools/`) and docs (`docs/`)**: `snake_case` (e.g., `seao_stream.rs`, `seaow_core_bridge.dart`, `flutter_packaging.test.mjs`, `deploy_updates.mjs`).
  - **TypeScript / ESM modules (`apps/desktop/web/`, `services/`)**: `camelCase` (`webAudioDeck.ts`, `frMobile.ts`, `connectProtocol.ts`).
  - **Kotlin classes & Svelte components**: `PascalCase` (`SeaowMediaService.kt`, `AndroidBluetoothRouter.kt`, `DesktopEditorialCard.svelte`).
- **Seaow** is the brand; **Music** is the product (`com.seaow.music`).

### Monorepo Structure (v2.4.0 Unified Flutter Material Design 3 Architecture)

```text
Music/
├── core/                              # Pure Rust shared domain core (engine + C-ABI + UniFFI)
│   ├── src/
│   │   ├── audio/                     # 10-band EQ, loudness normalization, volume-ramp crossfade, quality models
│   │   ├── auth/                      # 1-click Google Sign-In, SAPISIDHASH, v1.0.x identity/master.key migration
│   │   ├── catalog/ & ytm/            # InnerTube models/parsers, raw PL/OLAK/RD fix, Unicode sanitizer, synced lyrics
│   │   ├── resolver/                  # In-process oxc_parser + QuickJS-NG (rquickjs) 185 ms solver, FLAC/ALAC
│   │   ├── taste/                     # On-device TasteEngine (daypart ListeningContext, taste_reset, search rerank)
│   │   ├── offline/                   # Authenticated .seao v2 ChaCha20-Poly1305 vault & OfflineManager
│   │   ├── connect/ & sync/           # Connect WS, TogetherRoomSession (XXXX-XXXXX codes), Last.fm MobileSession
│   │   ├── desktop/                   # Desktop-only libmpv + seao:// RAM stream, CDP auth, SMTC/MPRIS2, Discord, OTA
│   │   ├── library/                   # Single-banner Seaow/Music paths & 0600/0700 secure FS helpers
│   │   ├── runtime.rs                 # Unified SeaowRuntime facade
│   │   └── ffi/                       # Shared Weak-cached FfiSeaowRuntime (UniFFI + panic-guarded JSON C-ABI)
│   └── Cargo.toml
│
├── apps/
│   ├── flutter/                       # Production Unified Flutter 3.50 M3 app (Android Mobile + Windows/Linux Desktop)
│   │   ├── lib/                       # core/ (Isolate dart:ffi), theme/, l10n/, models/, state/, widgets/, mobile/, desktop/
│   │   ├── android/                   # Reused Kotlin Media3 SeaowMediaService, OAuth, Bluetooth, OTA, 16 KB JNI
│   │   ├── linux/ & windows/          # Lean GTK3 / Win32 C++ runners (DWM rounded, HWND SMTC, 372x128 mini, tray)
│   │   ├── test/                      # foundation/, mobile/, desktop/ unit, widget & Skia golden PNG suites
│   │   └── pubspec.yaml               # Unified version: 2.4.0+2040000
│   ├── desktop/                       # Legacy Rust iced/shell/web reference retained version-aligned for regressions
│   └── android/                       # Legacy Jetpack Compose Android project retained version-aligned for regressions
│
├── services/                          # Self-hosted backend services (api, together, updates, web, stack)
├── tools/                             # Flutter & legacy packaging, verification & live CDN deployers
├── docs/                              # Architecture & platform specifications (architecture, desktop, mobile)
└── Cargo.toml                         # Root Rust workspace unifying core, apps/desktop/native & legacy apps/desktop/shell
```

### Code Craft & Modularity Standards
- **Strict file size budget**: Every modified or newly created project file must stay **`<= 700` lines** (`wc -l`). Refactor into cohesive domain submodules before reaching 700 lines.
- **Cohesive modularization**: Split modules by real domain responsibility behind clean facades (`mod.rs` in Rust, focused collaborators in Dart/Kotlin, typed barrels/submodules in TypeScript/Svelte).
- **Module doc headers & 100% English engineering surface**: Every code file starts with a concise English header (`//!`, `///`, KDoc, JSDoc). All code, identifiers, comments, documentation (`docs/`), and Conventional Commits must be 100% English (only localized user-facing UI tables such as `strings_fr.dart` use French).
- **Zero dead code & zero test weakening**: Delete replaced implementations and obsolete helpers immediately; never weaken, skip, or hardcode test assertions.

### Platform Boundary Rules
- Keep platform-specific shells and native bridges cleanly separated inside `apps/flutter/{lib/mobile,lib/desktop,android,linux,windows}`, shared `core/`, and legacy compatibility trees (`apps/desktop/`, `apps/android/`).
- Do not introduce new root-level directories, hyphenated directory names, or space-separated paths.

---

## 3. Calibration Protocol for LLMs & AI Coding Agents

1. **Read before editing**: Always inspect existing files and [docs/architecture.md](./docs/architecture.md), [docs/desktop.md](./docs/desktop.md), and [docs/mobile.md](./docs/mobile.md) before modifying code.
2. **Figma-First UI Workflow**:
   - Match approved Figma designs (`Seaow Music · Desktop` `https://www.figma.com/design/LiF31bsFYPVZ34uOix7d4G` and `Seaow Music · Mobile` `https://www.figma.com/design/QFUMRMRAhFto2q8N0WrC1A`).
   - Maintain strict parity between **Espresso Dark** (`#161210` surface / `#F2B880` primary) and **Crema Light** (`#FFF8F4` surface / `#784922` primary, WCAG AA contrast) tokens — never hardcode legacy crimson/zinc hexes.
3. **Design & Strict Consumer Zero-Jargon Invariants (Non-Negotiable)**:
   - **Minimalist premium craft & brand restraint**: Zero `"Seaow"` or `"Seaow Music"` text in main chrome (restricted strictly to `Settings -> About`).
   - **Typography**: Bundled static `Google Sans` (SIL OFL 1.1, `400/500/600/700`) across Mobile, Desktop, and Figma (`Google Sans Flex`).
   - **Material 3 Expressive Rounded Geometry**: GPU `ClipRRect`/`ClipOval`, `CircleShape` pills, **100% round Play/Pause buttons** with large optically centered Play triangle, borderless tonal player bar, full-bleed cover dissolve, borderless centered auto-scrolling lyrics (`• • •` instrumental dots), hover/touch-only frosted card Play buttons, and multi-column Library grids.
   - **Strict Consumer Zero-Jargon UX Policy**: Never expose technical, cryptographic, codec, internal codename, or diagnostic identifiers (`.seao v2`, `ChaCha20-Poly1305`, `AES-256-GCM`, `Minisign`, `-14 LUFS`, `cos/sin`, `lavfi`, `rquickjs`, manual cookie/`authuser` import forms, raw filesystem paths, raw state-machine enums, or developer log consoles) anywhere in French/English UI or Figma boards. Provide `Français / English` localization, 1-click Google Sign-In, Last.fm username+password sign-in, and discreet `"Reset my recommendations"` (`"Réinitialiser mes recommandations"`).
   - **Zero AI UI & Zero User API Key Inputs**: Never add AI badges/chat widgets or user-supplied API key fields.
   - **Unified Iconography & Player Modes**:
     - Mobile: conditional `Track | Video` (`Titre | Clip`) shown strictly when `has_video_clip == true`, symmetrical 3-tab `Lyrics · Focus · Queue` (`Focus` centered), and `Sleep Timer` + `Share` inside `···` overflow.
     - Desktop: pure audio 2-tab `Lyrics · Queue` (no video/clip toggle, no `Focus` mode, no `Sleep Timer`), icon-only Listen Together, clean Search pill without magnifying glass or `(Ctrl K)`, and `Ajouter un appareil` + remote peers only in Settings.
4. **Platform, Lifecycle, Self-Updater & Security Invariants**:
   - **Desktop**: Canonical `seaow-music.exe` (`seaow-music-linux-x86_64` / `SeaowMusic_latest_x86_64.deb` on Linux), strict `Seaow/<channel>` confinement, default `close_to_tray: false` (`✕` quits cleanly; optional native system tray icon), confined single-instance wakeup IPC (`instance.lock` + `wakeup.signal`), unmaximize-before-resize `372×128` Mini-Player, and streaming background self-updater (`SEAOW_UPDATE_RESTART` silent NSIS / self-extracting Linux bundle).
   - **Android**: Sole `AudioFocus` owner in `SeaowMediaService`, immediate playback stop and foreground notification dismissal on task swipe-close (`onTaskRemoved`) while preserving lockscreen & Home-background playback, `ExoPlayer.setPreferredAudioDevice` Bluetooth routing, and background OTA self-updater (`AndroidUpdatePolicy.canStart` supporting `""`, `"idle"`, `"available"`, `"completed"`, `"error"`, `"cancelled"`).
   - **Cryptography & Web CSP**: Preserve `.seao` v2 RAM-only decryption, Listen Together `AES-256-GCM` E2E, Minisign + SHA-256 update verification, and reference web `script-src 'self'` CSP (zero inline `<script>` tags).

---

## 4. Security & Zero-Secret Hygiene

- **Zero secrets in Git**: Never commit `.env` files, signing keys (`.jks`, `.keystore`, `.key`, `.pfx`, `.pem`, `.p12`), API tokens, private keys, or personal/operator server IPs.
- Operator signing keys live strictly outside this repository and are accessed solely via the Zero-Trust `seaowsign` oracle (`desktop`, `androidapk`, `discordid`) or out-of-tree environment variables.
- Report security vulnerabilities privately to the maintainer rather than opening a public issue.

---

## 5. Git Workflow, Verification & Signed Releases

1. **SSH-Signed Conventional Commits**: Sign commits with SSH (`gpg.format = ssh`, `commit.gpgsign = true`) using clear English Conventional Commits (`feat(flutter): ...`, `feat(core): ...`, `fix(android): ...`, `docs: ...`).
2. **Required Checks Before Merging or Tagging** (all must exit `0` with **0 warnings / 0 failures**):
   - Rust & Windows Cross-Check: `TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings`, `TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace`, `cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc`, and `cargo xwin build --release -p engine --target x86_64-pc-windows-msvc`
   - Unified Flutter App: `(cd apps/flutter && flutter analyze && flutter test)`
   - Desktop Packaging: `node --test tools/desktop/tests/native_packaging.test.mjs tools/desktop/tests/flutter_packaging.test.mjs`
   - Android Native & Packaging: `bash apps/android/tests/run_native_tests.sh` and `node --test tools/android/tests/*.test.cjs`
   - Reference Web UI: `pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test`
   - Backend Services: `node --test services/api/*.test.mjs services/together/*.test.mjs services/updates/*.test.mjs`
   - Hygiene Gates: `<= 700` lines/file across all touched files, zero consumer jargon, zero hyphens/spaces in module paths, and zero secrets/private IPs.
3. **Production Release Ordering**: Every production release (`vX.Y.Z`) builds Windows Flutter via fast cached `build_flutter_windows.yml` (zero Rust/signing on CI), assembles and signs locally via `seaowsign`, deploys live via `tools/desktop/deploy_updates.mjs` and `tools/android/deploy_android.mjs` (verified over HTTPS on `cdn.seaow.com` / `music.seaow.com` **before** pushing SSH-signed tag `vX.Y.Z`), and mirrors to GitHub Releases (`publish_github_release.yml`) attaching `.exe`, `.apk`, `.deb`, and `SHA256SUMS.txt`.

---

## 6. Questions & Proposals

For major architectural changes, new UI screens, or structural migrations, open an issue or concise design proposal describing the **problem**, **target structure**, and **trade-offs** before writing large amounts of code.
