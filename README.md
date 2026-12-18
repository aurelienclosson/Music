# Seaow Music

Cross-platform music player built with **Rust**, **Tauri 2**, **Svelte 5**, and **Kotlin / Android**, created and maintained by **Aurélien Closson** under the **Seaow** brand (**Seaow** = brand, **Music** = product).

---

## Highlights

- **Cross-Platform**: Windows, Linux (`.deb`, `.rpm`, `.AppImage`, Arch), and Android (`com.seaow.music`).
- **Audio & Playback**: Hardened `libmpv` playback on Desktop, self-contained Rust HTTP `206` Range proxy + 10-band WebAudio equalizer, loudness normalization, and equal-power crossfade on Mobile.
- **Offline Encrypted Storage (`.seao` v2)**: Chunked `ChaCha20-Poly1305` (64 KiB blocks) + `HKDF-SHA256`, RAM-only decryption, strict owner-only permissions, and atomic purge on sign-out.
- **Real-Time Features**: Synchronized karaoke lyrics, **Seaow Connect** multi-device playback handoff & remote control, **Listen Together** end-to-end encrypted (`AES-256-GCM`) listening rooms, Last.fm scrobbling, and Discord Rich Presence.
- **Proprietary Design System**: **Seaow Nocturne** (dark) & **Daylight** (light, WCAG AA) themes with unified iconography and `Inter` typography.

---

## Repository Structure

```text
Music/
├── core/                  # Pure Rust domain core (seaowcore: audio, catalog, connect, library, offline, sync, ffi)
├── apps/
│   ├── desktop/
│   │   ├── shell/         # Minimal Tauri 2 host shell (Windows & Linux + Android bridge)
│   │   ├── web/           # Svelte 5 frontend (Nocturne & Daylight UI)
│   │   └── assets/        # Desktop installers, Linux packaging, store assets
│   └── android/           # Native Android layer (Kotlin, manifests, resources, JVM tests)
├── services/              # Self-hosted backend services (api, together, updates, web, stack)
├── tools/                 # Build, verification, and release automation scripts
├── docs/                  # Architecture, platform guides, and invariants
├── CONTRIBUTING.md        # Single calibration guide for humans and LLMs
├── LICENSE                # PolyForm Noncommercial License 1.0.0
├── NOTICE                 # Required attribution notice
└── TRADEMARK.md           # Seaow brand protection policy
```

---

## Quick Validation

```bash
# Rust workspace (core + desktop shell)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Web frontend
pnpm --dir apps/desktop/web check
pnpm --dir apps/desktop/web test
pnpm --dir apps/desktop/web build

# Backend services & Android unit tests
node --test services/*/*.test.mjs
node --test tools/android/tests/*.test.cjs
```

---

## Contributing & Licensing

- **Contributors & AI Agents**: Read [CONTRIBUTING.md](./CONTRIBUTING.md) and [docs/architecture.md](./docs/architecture.md) before making any changes.
- **License**: [PolyForm Noncommercial License 1.0.0](./LICENSE) — noncommercial use, study, and modification are permitted; commercial use or monetization is prohibited without written permission.
- **Attribution & Brand**: Preserve [NOTICE](./NOTICE) in all copies and forks, and follow [TRADEMARK.md](./TRADEMARK.md) (distributed forks must rebrand while crediting the original project).
