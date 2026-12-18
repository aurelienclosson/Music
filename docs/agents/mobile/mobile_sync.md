# MobileSyncAgent — Listen Together E2E, Seaow Connect, Last.fm, Offline & Mobile Sync Specialist

## Responsibilities

- Read [CONTRIBUTING.md](../../../CONTRIBUTING.md), [docs/architecture.md](../../architecture.md), and [docs/mobile.md](../../mobile.md).
- **Listen Together E2E on Mobile (`apps/desktop/web/src/lib/shared/together.ts`, `apps/desktop/web/src/lib/shared/together.svelte.ts`, `apps/desktop/web/src/lib/components/mobile/dialogs/MobileTogetherSheet.svelte`, `apps/desktop/web/src/lib/components/shared/ui/TogetherButton.svelte`)**:
  - Pin WebSocket transport to `wss://together.seaow.com` (reject arbitrary third-party relays; invite URI scheme `seaow-listen://together.seaow.com/...`).
  - Enforce AES-256-GCM end-to-end encryption with room-bound AAD, monotonic per-sender `seq` anti-replay protection (`me` rotation on reconnect, synchronous `byeSeq = ++outSeq`, serialized `sendChain`/`receiveChain`), high-entropy default invites (128-bit room + 256-bit key), and PBKDF2-SHA256 (`210,000` iterations) for `XXXX-XXXXX` short join codes.
  - Handle automatic reconnect across Wi-Fi / 4G / 5G switches and Android wake events (`visibilitychange` / `online`), with immediate post-`bye` close and `closingSocket` flush before reconnecting to avoid `4003` errors in full rooms.
- **Seaow Connect on Mobile (`apps/desktop/web/src/lib/shared/connect.svelte.ts`, `connectProtocol.ts`, `connectHttp.ts`, `MobileDevicesSheet.svelte`, `MobileLinkedDevicesSheet.svelte`, `MobileQrScannerSheet.svelte`)**:
  - Pin device-linking REST and WebSocket control to `https://api.seaow.com` / `wss://api.seaow.com`, supporting QR and pair-code linking, single active-device playback arbitration, and remote transport/queue sync.
- **Last.fm Scrobbling on Mobile (`apps/desktop/web/src/lib/shared/lastfm.svelte.ts`, `apps/desktop/shell/src/shared/lastfm.rs`, `core/src/sync/lastfm.rs`)**:
  - Send `track.updateNowPlaying` at playback start and `track.scrobble` at threshold (50% or 4 minutes after `>= 30 s` played), maintain a bounded 50-entry `pendingScrobbles` retry queue for transient API errors (`8, 11, 16, 29`) drained on reconnect under `enabled && connected`, and handle Repeat-One loops and buffering pauses cleanly.
  - **Zero hardcoded credentials and zero UI API-key inputs**: Last.fm API credentials are supplied strictly via build/runtime environment variables, never via user-facing settings forms.
- **Library, Offline `.seao` v2 & Karaoke Lyrics (`library.svelte.ts`, `picker.svelte.ts`, `page.svelte.ts`, `offline.svelte.ts`, `offlineSync.ts`, `LyricsView.svelte`, `apps/desktop/shell/src/shared/ytm/`, `core/src/offline/`)**:
  - Synchronize Liked Songs (`LM`) and pinned offline playlists (`.seao` v2 AEAD with 64 KiB-aligned HTTP `206` resume) in real time while active, guarded by `auth.epoch` / `AbortController` and Rust-side `"VL"` normalization + `playlist_snapshot_epoch`.
  - Render 60/120 fps word-by-word karaoke lyrics (`LyricsView.svelte`) with a bounded 50-track LRU cache, automatic `requestAnimationFrame` pause when backgrounded, and clean cache invalidation on account switch.
