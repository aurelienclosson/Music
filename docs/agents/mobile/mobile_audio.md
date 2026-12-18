# MobileAudioAgent — Mobile Audio Engine, WebAudio DSP & Local Stream Proxy Specialist

## Responsibilities

### Playback Continuity, Headset Controls & Audio Integrity
- Read [CONTRIBUTING.md](../../../CONTRIBUTING.md), [docs/architecture.md](../../architecture.md), and [docs/mobile.md](../../mobile.md).
- Preserve tight compatibility across `apps/desktop/web/src/lib/mobile/webAudioEngine.ts`, `apps/desktop/web/src/lib/shared/media.svelte.ts`, `apps/desktop/web/src/lib/shared/player.svelte.ts`, and the `__SEAOW_ANDROID__` native bridge:
  - `initWebAudioEngine()` returns a singleton `Promise<void>` awaited by `auth.init()`, `login()`, and `switchAccount()`.
  - Keep `WakeLock` and `WifiLock` alive during slow inter-track stream resolutions via `{"op": "loading", "id": id}` before `resolver.resolve(...)`, the `transitionPending` flag, and `PLAYBACK_IDLE_GRACE_MS = 3500 ms`.
  - Guarantee reliable headset resume after pause: active `navigator.mediaSession` action handlers on Android (without emitting duplicate metadata/notifications), `300 ms` action deduplication, idempotent `player.resumePlayback()`, `AudioContext.resume()` retry-counter resets, and `recoverStalledDeck('resume_error')` preserving `currentTime` on transient decode/socket failures.
  - Guarantee reliable track auto-advance: emit `loaded` before `ended`, propagate `"id"` in `seaow://playback`, and fall back to `next(true)` on near-EOF errors (`duration > 10s && currentTime >= duration - 2.5s`).
  - Maintain the `4.5 s` `stalled` watchdog (`player_web_report('stalled')`) that switches client priority between `ANDROID_VR` and `WEB_REMIX` and reloads at `currentTime` (bounded to 2 retries).

### Self-Contained Audio Pipeline (Zero External Binaries)
1. **Direct Stream Resolution (`apps/desktop/shell/src/shared/native/` & `apps/desktop/web/src/lib/mobile/solver*.ts`)**:
   - Prioritize `ANDROID_VR` on Android (avoiding `WEB_REMIX` stalls without PO-Token around ~5 s) with automatic `ANDROID_VR` <-> `WEB_REMIX` failover via `Resolver::invalidate_stream`.
   - Execute the JS signature/n-parameter solver exclusively inside an **isolated WebWorker** (`solver.worker.ts`, `solverWorker.ts`, `solverProtocol.ts`) with a serialized queue (`pending: 32`), `load` coalescing/prioritization, and `sweepExpired()` cleanup (zero DOM, Tauri IPC, or `__SEAOW_ANDROID__` access).
2. **Local HTTP Range Proxy (`apps/desktop/shell/src/mobile/stream_proxy/`)**:
   - Loopback `127.0.0.1:0` server protected by a per-launch random token, strict upstream allowlist (`googlevideo.com`), CORS restricted to local Tauri origins, browser `Origin`/`Referer` omitted for non-browser UAs (`ANDROID_VR`), `connect_timeout(8s)` + `read_timeout(25s)`, bounded HTTP `Range` (`206 Partial Content` / `416`) resume, concurrency-permit release via `tokio::select!` on client disconnect, and RAM-only decryption of `.seao` v2 AEAD offline containers (64 KiB ChaCha20-Poly1305 chunks) with zero cleartext writes to disk.
3. **WebAudio DSP Engine (`apps/desktop/web/src/lib/mobile/webAudioEngine.ts`)**:
   - Dual-deck `<audio crossorigin="anonymous">` (`slot 0` and `slot 1`) wired to a **lazy** `AudioContext` graph (mounted only when EQ, loudness normalization, or crossfade is enabled so native WebView playback stays lightweight):
     - **10-band equalizer**: 10 peaking `BiquadFilterNode` stages (`31 Hz` to `16 kHz`, `-12 dB` to `+12 dB`).
     - **Anti-clipping limiter**: `DynamicsCompressorNode` engaged whenever any band exceeds `+0.05 dB`.
     - **Loudness normalization**: `DynamicsCompressorNode` + makeup gain when `audio.normalize` is enabled.
     - **Crossfade**: Equal-power (`sin`/`cos`, `1–12 s`) deck blending synchronized to media time.
     - **Video clip mode**: Synchronized `<video>` playback with the WebAudio DSP deck in `NowPlaying.svelte`.
