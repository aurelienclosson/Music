# BackendServicesAgent — InnerTube, Auth, Scrobbling & Self-Hosted Services

## Responsibilities

- **YouTube Music InnerTube Client (`core/src/catalog/` & `apps/desktop/shell/src/shared/ytm/`)**:
  - Pure Rust models (`core/src/catalog/model.rs`) and deterministic parsers (`core/src/catalog/parse/`), wired through `apps/desktop/shell/src/shared/ytm/`.
  - Search, suggestions, home, explore, charts, albums, artists (`songs_playlist_id`), playlists (`"VL"` normalization on `playlist_lock`, `seen_tokens` pagination loop guard, strict error propagation in `load_full_playlist`, atomic `set_cached_page_if_epoch` guard, create/edit/delete, Liked Songs `LM` sync), history (`FEmusic_history`), synchronized lyrics (`IOS_MUSIC` `timedLyricsData` + `WEB_REMIX` fallback), and user profile (`channelId`).
- **Google Authentication & Account Guards (`apps/desktop/shell/src/shared/auth/`)**:
  - `SAPISIDHASH` request signing, multi-account handling (`authuser` & `pageId`), YouTube Premium detection, and atomic `session_epoch` + `refresh_lock` guards preventing races across `auth_logout`, `refresh()`, and `auth_mobile_cookies()`.
  - In-memory mobile verification (`verify_and_apply_mobile_cookies`): validates `ytm.account_menu()` before writing `identity.json` or purging offline data, with atomic `session_epoch` rollback (`Err("mobile_auth_unverified")`) and account-switch detection even when `SAPISID`/`authuser` match.
  - Strict private permissions (`0600`/`0700`) under `Seaow/Music`.
- **Last.fm Scrobbling (`core/src/sync/lastfm.rs`, `apps/desktop/shell/src/shared/lastfm.rs`, `apps/desktop/web/src/lib/shared/lastfm.svelte.ts`)**:
  - Rust proxy `lastfm_post` avoiding browser CORS issues, MD5 API signing, `auth.getMobileSession`, `track.updateNowPlaying`, `track.scrobble` (50% or 4 min threshold after `>= 30 s`), and a bounded retry queue (50 entries) for transient failures.
  - Zero hardcoded secrets and zero UI API key fields: API credentials are provided strictly via environment variables (`SEAOW_LASTFM_API_KEY`, `SEAOW_LASTFM_API_SECRET`).
- **Discord Rich Presence (`apps/desktop/shell/src/desktop/presence.rs`, `apps/desktop/web/src/lib/desktop/presence.svelte.ts`)**:
  - Customizable Rich Presence card with progress bar and `https://music.youtube.com` links (`Card::fixed()` preserved, dedicated worker thread with bounded channel, disabled on Android), overridable via `SEAOW_DISCORD_APP_ID` / `SEAOW_DISCORD_CLIENT_ID`.
- **Self-Hosted Backend Stack (`services/stack/` & `services/`)**:
  - **Caddy Reverse Proxy (`services/stack/Caddyfile`, container `seaowcaddy`)**: Automated TLS termination for `seaow.com`, `www.seaow.com`, `music.seaow.com`, `cdn.seaow.com`, `together.seaow.com`, and `api.seaow.com`.
  - **`services/web/` (`seaowweb`, loopback `:8101`)**: Bilingual showcase pages for `seaow.com`, canonical `www.seaow.com` → `seaow.com` redirect (301), and `/`, `/privacy`, `/download` routes for `music.seaow.com`.
  - **`services/updates/` (`seaowupdates`, loopback `:8102`)**: Serves `/updates/*` and `/install.sh` on `https://cdn.seaow.com` and the `https://music.seaow.com` alias with strict security headers (`HSTS`, `CSP`, `nosniff`, `DENY`), `Range 206`/`416` streaming, `ETag`/`304`/`412`, `no-store` on `.json`/`.sig`/`.txt`, per-IP rate limiting, and atomic SSH/SCP publishing via `tools/shared/publish_updates_ssh.mjs` (configured strictly through `SEAOW_DEPLOY_USER`, `SEAOW_DEPLOY_HOST`, `SEAOW_DEPLOY_DIR`).
  - **`services/together/` (`seaowtogether`, loopback `:8103`)**: Node.js 22 WebSocket relay (`src/{server,room_manager,types}.ts`) on `wss://together.seaow.com` enforcing trusted Tauri WebSocket origins and HTTP/WS rate limits for client-side `AES-256-GCM` E2E rooms.
  - **`services/api/` (`seaowapi`, loopback `:8104`)**: Modular Node.js 22 + `ws` + `node:sqlite` Seaow Connect backend (`db.mjs`, `connectHub.mjs`, `routes.mjs`, `server.mjs`) on `https://api.seaow.com` / `wss://api.seaow.com` (6-character/QR pairing, SHA-256 bearer tokens verified via `crypto.timingSafeEqual`, single `activeDeviceId` sync, and real-time remote commands).
  - **Deployment Hygiene**: Never commit private host IPs, operator accounts, zone IDs, or credentials; deploy only via `tools/shared/deploy_server.ps1` and `tools/shared/publish_updates_ssh.mjs` using environment variables.
