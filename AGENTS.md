# Seaow Music — Agent Calibration & Cloud Handoff

This file is the entry point for **Full Stack / Mobile AI coding agents** working in `https://github.com/aurelienclosson/Music` (including **Antigravity Cloud Remote Agents** in the shared Remote project `Seaow`). Infrastructure work is tracked separately in `AGENT.infra.md`—do not overwrite or merge into `AGENT.infra.md`.

---

## 1. Mandatory Reading Order

Before editing code, read:
1. [CONTRIBUTING.md](./CONTRIBUTING.md) — licensing (`PolyForm Noncommercial 1.0.0`), strict naming rules (no hyphens/spaces in code paths), `<= 700` lines/file budget, 100% English engineering surface, and zero-secret hygiene.
2. [docs/architecture.md](./docs/architecture.md) — monorepo crate/module boundaries, storage hierarchy (`Seaow/Music`), playback/auth/security invariants, and verification commands.
3. Platform guide for your task: [docs/desktop.md](./docs/desktop.md) and [docs/native_desktop.md](./docs/native_desktop.md) (Windows/Linux) or [docs/mobile.md](./docs/mobile.md) (Android), plus [docs/agents/README.md](./docs/agents/README.md) for specialized subagent boundaries.

---

## 2. Cloud Remote Agents Workflow (`Seaow`)

- **Private Specs & Roadmap (Outline)**: Use the personal `seaowoutline` skill to read and update the **`Seaow Music`** master document (collection `Projects`) for current release versions, live architecture notes, and roadmap priorities.
- **Design Source of Truth (Penpot-First)**: Never modify production UI (`apps/desktop/web/`) before updating and visually auditing (`export_shape`) the corresponding screen on the self-hosted Penpot instance (`seaowpenpot` skill, team `Seaow`, project `Seaow Music`: `Seaow Music · Desktop UI` and `Seaow Music · Mobile UI`) and getting explicit user approval. Never use Penpot Cloud.
- **Visual QA (`/browser`)**: `.agents/environment.json` installs Web + Service dependencies and starts the Vite dev server on `http://localhost:5183` (`web-dev` terminal) so `/browser` can immediately inspect Nocturne & Daylight layouts across desktop and mobile viewports.
- **Zero-Trust Delivery & Cloud VM Release**: Operator signing keys (Minisign, Android keystore) and production SSH credentials are never stored inside the Cloud sandbox. Deliver verified changes via modular SSH-signed commits directly on `main` (or scoped feature branches / Pull Requests when requested). Multi-platform release builds (Linux, Windows, Android) run directly on the Cloud VM, sign artifacts out-of-tree via the Zero-Trust `seaowsign` oracle (`desktop`, `androidui`, `androidapk`, `discordid`), and publish atomically to `music.seaow.com` / `cdn.seaow.com` via `tools/desktop/deploy_updates.mjs`, `tools/android/deploy_android.mjs`, and `tools/android/deploy_ui_bundle.mjs`.

---

## 3. Non-Negotiable Product & Engineering Invariants

- **Design craft**: Minimalist premium UI, strict Nocturne/Daylight parity (`--seaow-*` tokens), `Inter` font everywhere (never `Inter Tight`), zero `"Seaow"` / `"Seaow Music"` text in main UI chrome (reserved for Settings → About), zero AI UI or user API key fields.
- **Platform separation**: Keep `desktop/`, `mobile/` (`android/`), and `shared/` (`core/`) strictly isolated. Desktop player uses 2 tabs (`Lyrics · Queue`, no Focus/SleepTimer); Mobile player uses 3 tabs (`Lyrics · Focus · Queue`).
- **Security & playback**: Strict CSP (`script-src 'self'`, 0 inline `<script>` tags in `apps/desktop/web/build/index.html`), `.seao` v2 AEAD encryption (`ChaCha20-Poly1305`), Listen Together E2E (`AES-256-GCM`), and Android `SeaowMediaService` must never request duplicate `AudioFocus`.

---

## 4. Verification Suite

```bash
pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test && pnpm --dir apps/desktop/web build
node --test services/*/*.test.mjs
node --test tools/desktop/tests/native_packaging.test.mjs
node --test tools/android/tests/*.test.cjs
cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
bash apps/android/tests/run_native_tests.sh
```

> Note: On Linux containers without GTK/WebKit2GTK system headers, run `cargo clippy -p seaowcore --all-targets -- -D warnings && cargo test -p seaowcore` to validate the pure Rust core; run the full workspace check whenever system Tauri dependencies are available.
