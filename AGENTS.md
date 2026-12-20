# Seaow Music — Agent Calibration & Cloud Handoff (v2.0.0 Full Native)

This file is the entry point for **Full Stack / Mobile AI coding agents** working in `https://github.com/aurelienclosson/Music` (including **Antigravity Cloud Remote Agents** in the shared Remote project `Seaow`). Infrastructure work is tracked separately in `AGENT.infra.md` — do not overwrite or merge into `AGENT.infra.md`.

---

## 1. Mandatory Reading Order

Before editing code, read:
1. [CONTRIBUTING.md](./CONTRIBUTING.md) — licensing (`PolyForm Noncommercial 1.0.0`), strict naming rules (no hyphens/spaces in code paths), `<= 700` lines/file budget, 100% English engineering surface, and zero-secret hygiene.
2. [docs/architecture.md](./docs/architecture.md) — v2.0.0 Full Native monorepo layout (`core/` `seaowcore`, 1-process `apps/desktop/native/` `seaowdesktop`, pure-native `apps/android/`), storage hierarchy (`Seaow/Music`), playback/auth/security invariants, and verification commands.
3. Platform guide for your task: [docs/desktop.md](./docs/desktop.md) and [docs/native_desktop.md](./docs/native_desktop.md) (Windows/Linux) or [docs/mobile.md](./docs/mobile.md) (Android), plus [docs/agents/README.md](./docs/agents/README.md) for specialized subagent boundaries.

---

## 2. v2.0.0 Full Native Stack & Cloud Workflow (`Seaow`)

- **Shared Rust Core (`core/`, `seaowcore`)**: Unified `SeaowRuntime` + stateful UniFFI `FfiSeaowRuntime` (54 methods) powering `oxc_parser` + persistent QuickJS-NG (`rquickjs`) 185 ms JS solving, automatic stereo FLAC/ALAC Lossless readiness, on-device `TasteEngine` Smart Flow (Anti-15-Skips session pivot, Markov transitions, search re-ranking), InnerTube HTTP, `.seao` v2 offline manager, Connect/Together E2E WebSockets, and Last.fm scrobbling.
- **Production Clients**:
  - **Desktop (`apps/desktop/native/`, `seaowdesktop`)**: 1-process pure-Rust `iced 0.13 + wgpu + libmpv` (in-RAM `seao://` decryption, zero WebView2/WebKit2GTK/Deno/`yt-dlp`), packaged on Linux via `tools/desktop/build_native_linux.sh` and `tools/desktop/build_native_windows_nsis.sh` (`makensis`).
  - **Android (`apps/android/`, `com.seaow.music`, `versionCode: 2000000`)**: Pure Kotlin + Jetpack Compose + Media3 `ExoPlayer` / `MediaLibraryService` + Coil 3 + UniFFI `libseaowcore.so` (16 KB ELF alignment, zero Tauri, zero startup WebView).
  - **Legacy Compatibility (`apps/desktop/shell/`, `apps/desktop/web/`)**: Retained version-aligned (`2.0.0`) so workspace checks, `manifest_verifier`, and web tests remain green.
- **Private Specs & Roadmap (Outline)**: Use the personal `seaowoutline` skill to read and update the **`Seaow Music`** master document (collection `Projects`).
- **Design Source of Truth (Penpot-First)**: Never alter production UI before updating and visually auditing (`export_shape`) the corresponding screen on self-hosted Penpot (`seaowpenpot` skill, team `Seaow`, project `Seaow Music`: `Seaow Music · Desktop UI` and `Seaow Music · Mobile UI`) and getting explicit user approval. Never use Penpot Cloud.
- **Zero-Trust Delivery, Cloud VM Release & GitHub Releases**: Operator signing keys (Minisign, Android keystore) and production SSH credentials are never stored inside the Cloud sandbox. Deliver verified changes via modular SSH-signed commits and tags on `main`, sign release artifacts out-of-tree via `seaowsign` (`desktop`, `androidui`, `androidapk`, `discordid`), publish atomically to `music.seaow.com` / `cdn.seaow.com`, **and always publish a matching GitHub Release (`vX.Y.Z`) via `gh workflow run publish_github_release.yml -f tag=vX.Y.Z` attaching the signed Windows Setup `.exe`, Android `.apk`, Linux `.deb`, and `SHA256SUMS.txt`**.

---

## 3. Non-Negotiable Product & Engineering Invariants

- **Design craft**: Minimalist premium UI, strict Espresso Dark / Crema Light parity, static `Google Sans` (SIL OFL 1.1) font everywhere, zero `"Seaow"` / `"Seaow Music"` text in main UI chrome (reserved for Settings -> About), zero marketing tags, zero AI UI or user API key fields.
- **Platform separation**: Keep `apps/desktop/native/`, `apps/android/`, and `core/` strictly isolated. Desktop player uses 2 tabs (`Lyrics · Queue`, no Focus/SleepTimer); Mobile player uses 3 tabs (`Lyrics · Focus · Queue`).
- **Security & playback**: Hermetic `oxc_parser` + QuickJS-NG solver (zero `deno`/`yt-dlp`), `.seao` v2 AEAD encryption (`ChaCha20-Poly1305`, RAM-only decryption), Listen Together E2E (`AES-256-GCM`), private on-device `TasteEngine` (`taste.json` `0600`, wiped on sign-out/account switch), strict CSP (`script-src 'self'`, 0 inline `<script>` in legacy web build), and Media3 `ExoPlayer` inside `SeaowMediaService` as the sole Android `AudioFocus` owner.

---

## 4. Verification Suite

```bash
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc
bash apps/android/tests/run_native_tests.sh
node --test services/api/*.test.mjs services/together/*.test.mjs services/updates/*.test.mjs
node --test tools/desktop/tests/native_packaging.test.mjs
node --test tools/android/tests/*.test.cjs
pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test
```
