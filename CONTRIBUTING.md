# Contributing to Seaow Music (Humans & LLMs)

Welcome to **Seaow Music** (`https://github.com/aurelienclosson/Music`), an independent, cross-platform music player created and maintained by **Aurélien Closson** under the **Seaow** brand (**Seaow** = brand, **Music** = product).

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
- Prefer short, single-word, lowercase folder names reflecting clear ownership (`core`, `apps`, `desktop`, `android`, `services`, `tools`, `docs`).
- Ecosystem casing must stay uniform across the entire repository:
  - **Rust (`core/`, `apps/desktop/shell/`), tooling (`tools/`), and docs (`docs/`)**: `snake_case` (e.g., `stream_proxy/`, `manifest_verifier.rs`, `publish_updates_ssh.mjs`).
  - **TypeScript / ESM modules (`apps/desktop/web/`, `services/`)**: `camelCase` (`webAudioDeck.ts`, `connectProtocol.ts`, `verifyUiE2e.mjs`).
  - **Svelte components & Kotlin classes**: `PascalCase` (`NowPlayingDesktopFocus.svelte`, `AndroidBluetoothRouter.kt`).
- **Seaow** is the brand; **Music** is the product (`com.seaow.music`).

### Target Monorepo Structure (Tier B — Clean Multi-Platform Architecture)

All new modules and refactoring work must converge toward this exact structure:

```text
Music/
├── core/                              # Pure Rust domain core (shared by Desktop, Android, future iOS)
│   ├── src/
│   │   ├── audio/                     # Playback engine, decoder, EQ, crossfade
│   │   ├── catalog/                   # Stream resolution, search, lyrics, podcasts
│   │   ├── connect/                   # Seaow Connect & Listen Together protocols
│   │   ├── library/                   # SQLite storage, playlists, likes, history
│   │   ├── offline/                   # Encrypted .seao v2 storage & downloads
│   │   ├── sync/                      # Auth, account state, Last.fm scrobbling
│   │   └── ffi/                       # UniFFI bridge (Kotlin / Swift bindings)
│   └── Cargo.toml
│
├── apps/
│   ├── desktop/                       # Windows & Linux app (no root src-tauri)
│   │   ├── shell/                     # Minimal Tauri shell (window, tray, shortcuts, Discord, updater)
│   │   ├── web/                       # Svelte 5 Desktop UI
│   │   └── assets/                    # Desktop icons & installers
│   │
│   └── android/                       # Native Android app (Kotlin + Jetpack Compose + Media3)
│       ├── app/src/main/
│       │   ├── kotlin/com/seaow/music/
│       │   │   ├── ui/                # Compose screens (home, explore, library, player, focus, settings)
│       │   │   ├── theme/             # Nocturne & Daylight tokens (matching apps/desktop/web/src/lib/design/tokens.css)
│       │   │   ├── media/             # Media3 / ExoPlayer, MediaSession, Bluetooth, lockscreen
│       │   │   └── bridge/            # Direct calls to core/ via UniFFI
│       │   └── res/
│       └── build.gradle.kts
│
├── services/                          # Self-hosted backend services (zero secrets committed)
│   ├── api/                           # Primary API & Connect relay
│   ├── together/                      # Listen Together E2E WebSocket relay
│   ├── updates/                       # Desktop & Android update distribution
│   ├── web/                           # Landing site
│   └── stack/                         # Docker Compose + Caddy reverse-proxy stack
│
├── tools/                             # Build, verification, and release automation scripts
├── docs/                              # Architecture & protocol specs (.seao, Connect)
└── Cargo.toml                         # Root Rust workspace unifying core + apps/desktop/shell
```

### Code Craft & Modularity Standards
- **File size budget**: Keep every production source file **≤ 700 lines** (hard ceiling **800 lines**; only flat i18n translation tables like `en.ts` / `fr.ts` are exempt). If a feature pushes a file past 700 lines, refactor it into cohesive domain submodules **before** merging.
- **Cohesive modularization, never arbitrary slicing**: Split modules by real domain responsibility behind a thin facade (`mod.rs` in Rust, barrel/facade file in TS/Svelte, focused collaborators in Kotlin) preserving clean public APIs.
- **Module doc headers**: Every code file must start with a concise English header (`//!` in Rust, KDoc in Kotlin, JSDoc in TS/JS) stating what it owns and which invariants it enforces.
- **100% English engineering surface**: All code, comments, module headers, docs (`docs/`), and commit messages must be written in clear English (only user-facing i18n strings in `i18n/fr.ts` or localized UI labels use French).
- **Zero dead code**: Delete replaced implementations, unused wrappers, and obsolete deployment/config artifacts immediately. Never leave commented-out code blocks or orphan files behind.
- **Zero test weakening**: Never delete, skip, or dilute an assertion to make a test pass. When refactoring moves code across submodules, keep 100% of invariant checks intact.

### Platform Boundary Rules
- **Never mix Desktop and Mobile UI logic.** Keep platform-specific code strictly separated (`desktop/` vs `mobile/` / `android/`) and shared domain logic inside `core/` (or `shared/` for Tauri/Web runtime adapters).
- Do not introduce new root-level directories, hyphenated directory names, or space-separated paths.
- Keep commits modular: never combine an architectural move with unrelated feature changes.

---

## 3. Calibration Protocol for LLMs & AI Coding Agents

If you are an AI agent (or a human prompting an AI agent) working in this repository, **follow these rules strictly**:

1. **Read before editing**: Always inspect existing files, platform boundaries, and [docs/architecture.md](./docs/architecture.md) (plus [docs/desktop.md](./docs/desktop.md) or [docs/mobile.md](./docs/mobile.md) for platform work) before modifying code. Never guess file paths, APIs, or store shapes.
2. **Penpot-First UI Workflow**:
   - Never alter production UI layouts, visual styles, icons, typography, or visible copy without matching an approved design mockup.
   - Maintain strict parity between **Nocturne** (dark) and **Daylight** (light, WCAG AA contrast) themes using design tokens—never hardcode ad-hoc colors when a token exists.
3. **Design Invariants (Non-Negotiable)**:
   - **Minimalist, premium craft**: Clean, atmospheric, zero visual clutter, and zero generic template chrome (no gratuitous neon borders, arbitrary glowing gradients, or SaaS dashboard cards).
   - **Zero App Name in Main Chrome**: Never display `"Seaow"` or `"Seaow Music"` text in the sidebar, top bar, or main screens (keep the emblem logo only; text branding belongs exclusively in Settings → About).
   - **Typography**: `Google Sans` (SIL OFL 1.1) everywhere (reject condensed/tight variants), with optical centering on buttons/pills and descender-safe line-heights (`leading-[1.2..1.25]`).
   - **Zero AI UI & Zero User API Key Fields**: Never add AI chat widgets, AI-labeled UI badges, or user-facing API key inputs (Gemini, Last.fm, Discord, etc.).
   - **Unified Icon Language**:
     - Completed offline download: `download-done` (green solid badge + white check).
     - Track in playlist vs add to playlist: `playlist-done` (green solid badge + white check) vs neutral `list-plus`.
     - Uniform track row actions: `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]`.
     - Player mode tabs: `Lyrics · Focus · Queue` on Mobile (symmetrical tabs, `Focus` optically centered under `Pause`) and `Lyrics · Queue` on Desktop (no Focus mode or Sleep Timer on PC).
4. **Platform & Audio Invariants**:
   - Respect offline `.seao` v2 encryption (ChaCha20-Poly1305 64 KB chunks, HKDF-SHA256, RAM-only decryption, `0600`/`0700` permissions, atomic purge on sign-out).
   - Respect Listen Together E2E security (AES-256-GCM with room-bound AAD, monotonic anti-replay `seq`).
   - Preserve strict CSP (`script-src 'self'`, zero inline `<script>` tags) and window/WebView origin guards.
   - On Android, never request duplicate `AudioFocus` or break hardware media button / Bluetooth routing.
5. **Minimal, Honest Verification**:
   - Run the relevant typechecks, linters, unit tests, and build checks before declaring work done.
   - Never claim a test passed unless you actually ran it and observed exit code `0`.
   - Never bypass permission checks, tests, linters, or security boundaries.

---

## 4. Security & Zero-Secret Hygiene

- **Zero secrets in Git**: Never commit `.env` files, signing keys (`.jks`, `.keystore`, `.key`, `.pfx`, `.pem`, `.p12`), API tokens, private keys, or personal/operator server IPs.
- Operator signing keys live strictly outside this repository (isolated on the operator signing workspace, never inside the working tree).
- Provide `.env.example` templates with placeholder values only.
- If you discover a security vulnerability, report it privately to the maintainer rather than opening a public issue.

---

## 5. Git Workflow & Signed Commits

1. **SSH-Signed Commits**: Maintainer and trusted commits are signed with SSH (`gpg.format = ssh`, `commit.gpgsign = true`). Contributors are strongly encouraged to sign commits as well.
2. **Conventional Commits**: Use clear, concise English commit messages:
   - `feat(core): add gapless track prebuffer`
   - `fix(android): preserve Bluetooth output selection across relaunch`
   - `refactor(desktop): isolate shell commands from core domain`
   - `docs(contributing): document target monorepo layout`
3. **Scoped Diffs**: Keep pull requests focused on a single concern. Do not stage unrelated artifacts, scratch files, or generated build outputs.
4. **Required Checks Before Opening a PR** (all must pass with **0 warnings / 0 failures**):
   - Rust: `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
   - Web / Desktop UI: `pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test && pnpm --dir apps/desktop/web build` (verify 0 inline `<script>` in `apps/desktop/web/build/index.html`)
   - Android / Mobile: `apps/android/tests/run_native_tests.sh` (or `.ps1 -CheckAndroidApi`) and `node --test tools/android/tests/*.test.cjs`
   - Backend Services: `node --test services/*/*.test.mjs`
   - Modularity & Hygiene: verify no newly added/edited production file exceeds 700 lines, no hyphens/spaces were introduced in paths, and no private IPs/secrets exist in the diff.
5. **GitHub Releases on Every Production Tag**: Every production release (`vX.Y.Z`) published to `cdn.seaow.com` must also publish a matching GitHub Release attaching the signed Windows Setup `.exe`, Android `.apk`, Linux `.deb`, and `SHA256SUMS.txt`.

---

## 6. Questions & Proposals

For major architectural changes, new UI screens, or structural migrations:
- Open an issue or short design proposal first describing the **problem**, **target structure**, and **trade-offs** before writing large amounts of code.
