# Seaow Showcase Web (`seaow.com` & `music.seaow.com`)

Self-hosted Node.js 22 service serving the bilingual Daylight/Nocturne showcase pages for `seaow.com`, `www.seaow.com` (301 redirect), and the `/`, `/download`, `/privacy` routes of `music.seaow.com`.

## Local Tests
```bash
node --test services/web/handler.test.mjs services/web/server.test.mjs
```

Deployed via Docker Compose in [services/stack/compose.yaml](../stack/compose.yaml).
