# Seaow Production Stack (GCP VM `seaow`)

Self-hosted Docker Compose + Caddy stack for Seaow Music backend services (`seaowweb`, `seaowupdates`, `seaowtogether`, `seaowapi`).

## Services

| Container | Upstream Port | Public Hostnames | Persistent Host Volume |
| :--- | :--- | :--- | :--- |
| `seaowcaddy` | `:80`, `:443` (`host`) | All domains below (auto Let's Encrypt TLS) | `/opt/seaow/caddydata`, `/opt/seaow/caddyconfig` |
| `seaowweb` | `127.0.0.1:8101` | `seaow.com`, `www.seaow.com`, showcase routes of `music.seaow.com` | — |
| `seaowupdates` | `127.0.0.1:8102` | `cdn.seaow.com`, `music.seaow.com` (`/updates/*`, `/install.sh`) | `/opt/seaow/updates` (`:ro`) |
| `seaowtogether` | `127.0.0.1:8103` | `together.seaow.com` (HTTP + E2E WebSocket) | — |
| `seaowapi` | `127.0.0.1:8104` | `api.seaow.com` (Seaow Connect HTTP + WebSocket + SQLite) | `/opt/seaow/apidata` (`:rw`) |

## Operations

```bash
cd /opt/seaow/stack/services/stack
docker compose up -d --build
docker compose ps
docker compose logs -f seaowcaddy seaowapi seaowupdates seaowtogether seaowweb
```
