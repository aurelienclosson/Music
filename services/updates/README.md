# Seaow Music Updates (`cdn.seaow.com` & `music.seaow.com`)

Self-hosted Node.js 22 service distributing signed Seaow Music Desktop & Android updates (`/updates/*` and `/install.sh`) from `/data/updates` with strict security headers, `Range 206`/`416`, `ETag`/`304`/`412`, `no-store` manifests, and rate limiting.

## Local Tests
```bash
node --test services/updates/handler.test.mjs services/updates/server.test.mjs
```

Deployed via Docker Compose in [services/stack/compose.yaml](../stack/compose.yaml).
