# Seaow Connect API (`api.seaow.com`)

Self-hosted Node.js 22 + SQLite (`node:sqlite`) + WebSocket (`ws`) service powering **Seaow Connect** real-time device pairing, active-device synchronization, and remote playback control across Mobile and Desktop.

## Endpoints
- `GET /health` / `GET /v1/status`
- `POST /v1/connect/pair/create`
- `POST /v1/connect/pair/claim`
- `GET /v1/connect/devices?groupId=<id>` (`Authorization: Bearer <token>`, `X-Seaow-Device-Id: <id>`)
- `DELETE /v1/connect/devices/:deviceId?groupId=<id>`
- `GET /v1/connect/ws?groupId=<id>&deviceId=<id>`

## Local Tests
```bash
node --test services/api/server.test.mjs
```

Deployed via Docker Compose in [services/stack/compose.yaml](../stack/compose.yaml).
