# Seaow Music — Agent Calibration & Cloud Handoff (v2.4.0 Unified Flutter Material Design 3)

This file is the entry point for **Full Stack / Mobile AI coding agents** working in `https://github.com/aurelienclosson/Music` (including **Antigravity Cloud Remote Agents** in the shared Remote project `Seaow`). Infrastructure work is tracked separately in `AGENT.infra.md` — do not overwrite or merge into `AGENT.infra.md`.

---

## 1. Mandatory Reading Order

Before editing code, read:
1. [CONTRIBUTING.md](./CONTRIBUTING.md) — licensing (`PolyForm Noncommercial 1.0.0`), strict naming rules (no hyphens/spaces in code paths), `<= 700` lines/file budget, 100% English engineering surface, and zero-secret hygiene.
2. [docs/architecture.md](./docs/architecture.md) — v2.4.0 Unified Flutter Material Design 3 monorepo layout (`core/` `seaowcore` with C-ABI + UniFFI + desktop engine, unified `apps/flutter/` targeting Android Mobile + Windows/Linux Desktop, plus legacy Cargo workspace continuity), storage hierarchy (`Seaow/Music`), playback/auth/security invariants, and verification commands.
3. Platform guide for your task: [docs/desktop.md](./docs/desktop.md) (Windows/Linux) or [docs/mobile.md](./docs/mobile.md) (Android), plus [docs/agents/README.md](./docs/agents/README.md) for specialized subagent boundaries.

---

## 2. v2.4.0 Unified Flutter Material Design 3 Stack & Cloud Workflow (`Seaow`)

- **Shared Rust Core (`core/`, `seaowcore`)**: Unified `SeaowRuntime` + process-wide `Weak`-cached `FfiSeaowRuntime` exposed via BOTH UniFFI (`seaowcore_bindgen`) AND the panic-guarded C-ABI JSON bridge (`seaow_c_open`, `seaow_c_invoke`, `seaow_c_close`, `seaow_c_free_string`, `seaow_c_version`), plus target-gated desktop engine (`core/src/desktop/` for `libmpv` FFI + RAM-only `seao://` AEAD stream + dual-deck equal-power crossfade, CDP Google auth, `souvlaki` SMTC/MPRIS2, Discord RPC IPC, `SingleInstanceGuard`, autostart, and Minisign+SHA-256 updater).
- **Production Client (`apps/flutter/`, `2.4.0+2040000`)**:
  - **Mobile Android (`apps/flutter/lib/mobile/` + `apps/flutter/android/`, `com.seaow.music`, `versionCode: 2040000`)**: Unified Flutter 3.50 Material Design 3 UI paired with hardened native Kotlin Media3 `SeaowMediaService` (`onTaskRemoved` instant stop), `SeaowExoPlayerEngine`, `SeaowSeaoDataSource` (in-RAM `.seao` v2 decryption), `AndroidAuthFlow`, `AndroidBluetoothRouter`, `AndroidUpdateController`, and `16 KB` aligned `arm64-v8a` `libseaowcore.so`.
  - **Desktop Windows & Linux (`apps/flutter/lib/desktop/` + `apps/flutter/{windows,linux}/runner/`)**: Responsive Flutter M3 Desktop shell (`1440x900` + `372x128` Mini-Player) with lean C++ `MethodChannel("com.seaow.music/desktop_window")` (Win11 DWM rounded corners, raw `HWND` SMTC binding, unmaximize-before-mini-resize, close intercept, native tray). Packaged via `.github/workflows/build_flutter_windows.yml` (Flutter-only, zero Rust/signing on CI), `tools/desktop/build_flutter_windows_nsis.sh` + `flutter_installer.nsi` (`SEAOW_UPDATE_RESTART` silent OTA), and `tools/desktop/build_flutter_linux.sh` (`.deb` + self-extracting `seaow-music-linux-x86_64`).
  - **Legacy Compatibility (`apps/desktop/native/`, `apps/desktop/shell/`, `apps/desktop/web/`, `apps/android/`)**: Retained version-aligned (`2.4.0`) so workspace checks, native packaging, Android native tests, and web tests remain green.
- **Private Specs & Roadmap (Outline)**: Use the personal `seaowoutline` skill to read and update the **`Seaow Music`** master document (collection `Projects`).
- **Design Source of Truth (Penpot-First)**: Match approved self-hosted Penpot boards (`seaowpenpot` skill, team `Seaow`, project `Seaow Music`: `Seaow Music · Desktop UI` and `Seaow Music · Mobile UI`). Never use Penpot Cloud.
- **Zero-Trust Delivery, Cloud VM Release & GitHub Releases**: Operator signing keys never enter the repo or GitHub Actions. Cross-compile Rust locally (`cargo-xwin` / NDK), sign artifacts locally via `seaowsign` (`desktop`, `androidapk`, `discordid`), deploy atomically to `cdn.seaow.com` / `music.seaow.com` and verify HTTPS **before** pushing SSH-signed tag `vX.Y.Z`, then mirror via `gh workflow run publish_github_release.yml -f tag=vX.Y.Z`.

---

## 3. Non-Negotiable Product & Engineering Invariants

- **Design craft**: Minimalist premium M3 UI, strict Espresso Dark (`#161210`/`#F2B880`) / Crema Light (`#FFF8F4`/`#784922`) parity, static `Google Sans` (`400/500/600/700`) everywhere, GPU `ClipRRect` rounded geometry, zero `"Seaow"` / `"Seaow Music"` text in main chrome (reserved for `Settings -> About`), zero marketing tags, zero Car Mode, zero technical jargon, zero AI UI or user API key fields.
- **Platform separation**: Mobile uses 3 tabs (`Lyrics · Focus · Queue`, conditional `Track | Video` strictly when `has_video_clip == true`, `Sleep Timer` inside `···`); Desktop uses 2 tabs (`Lyrics · Queue`, no video toggle, no Focus/Sleep Timer).
- **Security & playback**: Hermetic `oxc_parser` + QuickJS-NG solver (zero `deno`/`yt-dlp`), `.seao` v2 AEAD encryption (`ChaCha20-Poly1305`, RAM-only decryption), Listen Together E2E (`AES-256-GCM`), private on-device `TasteEngine` (`taste.json` `0600`, wiped on sign-out/account switch), and Media3 `ExoPlayer` inside `SeaowMediaService` as sole Android `AudioFocus` owner.

---

## 4. Verification Suite

```bash
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo clippy --workspace --all-targets -- -D warnings
TAURI_CONFIG='{"bundle":{"resources":null}}' cargo test --workspace
cargo xwin check -p seaowdesktop --target x86_64-pc-windows-msvc
cargo xwin build --release -p seaowcore --target x86_64-pc-windows-msvc
(cd apps/flutter && flutter analyze && flutter test)
bash apps/android/tests/run_native_tests.sh
node --test services/api/*.test.mjs services/together/*.test.mjs services/updates/*.test.mjs
node --test tools/desktop/tests/native_packaging.test.mjs tools/desktop/tests/flutter_packaging.test.mjs
node --test tools/android/tests/*.test.cjs
pnpm --dir apps/desktop/web check && pnpm --dir apps/desktop/web test
```

---

## 5. SSH Host `workspace`

- **Session identity**: Full Stack Engineer sessions run as user `lyra` on the `workspace` SSH Host.
- **Permissions & boundaries**: No `sudo`, no `docker`, and no infrastructure secrets (no NetBird, GCP, DNS, signing keys, or production SSH credentials). Never attempt to escalate privileges or read other users' home directories.
- **Directories & build caches**: Repository checkout lives in `~/work/Music` (`~/work` points to the dedicated agent disk `/srv/agydata/lyra/work`). User-space toolchains and caches (`CARGO_HOME`, `RUSTUP_HOME`, `GRADLE_USER_HOME`, `PNPM_HOME`, `COREPACK_HOME`, `npm_config_cache`, `pnpm_config_store_dir`, `ANDROID_HOME`/`ANDROID_SDK_ROOT`, `ANDROID_NDK_HOME`) live under `/srv/agydata/lyra/cache` (persisted in `~/.bashrc`, block `SEAOW_BUILDENV`).
- **Environment check-up**: Run read-only `lyracheck` on user request or when diagnosing environment issues (not routinely on every session).
- **Coordination with Iris (Infrastructure Engineer)**: Read-only infrastructure state is exposed in `~/infra/MEMORY.md` and Outline document **`Seaow Infra · État`** (never edit). Request system packages or infrastructure changes in Outline document **`Seaow Infra · Demandes`** (collection `Projects`), and keep product reference **`Seaow Music`** up to date.
