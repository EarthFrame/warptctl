# Fleet power aggregator

Polls `warpt-power-daemon` endpoints, aggregates power, persists history, and serves a public dashboard and API.

**New to deployment?** Start with **[QUICKSTART.md](../QUICKSTART.md)**.

## Quick start

```sh
cd deploy/aggregator
./setup.sh
# Edit .env (TUNNEL_TOKEN) and optionally config/nodes.yaml
./up.sh up -d --build
```

`./up.sh` uses `docker-compose.yml` + `docker-compose.tailnet.yml` so the collector can reach tailnet URLs. If `AGGREGATOR_LOCAL_DAEMON=true` in `.env`, it also applies `docker-compose.local.yml`.

## Node URLs

`config/nodes.yaml` lists any base URL the aggregator can reach:

```yaml
nodes:
  - id: node-01
    name: Lab GPU
    url: http://node-01.your-tailnet.ts.net   # default — tailnet

  - id: node-public
    name: Remote site
    url: https://node2.example.com            # optional public tunnel
```

Or poll the local daemon without a yaml entry:

```sh
AGGREGATOR_LOCAL_DAEMON=true
```

## Architecture

```
Internet → Cloudflare → cloudflared → nginx → FastAPI aggregator
                                                      ↓
                              polls nodes.yaml URLs (tailnet, https, …)
```

**Data layout** (`/data` volume):

- `events.jsonl` — append-only poll log (source of truth)
- `rollups/hourly/*.json` — sealed hourly buckets (7-day retention)
- `rollups/daily/*.json` — sealed daily buckets (365-day retention)
- `rollups/*/_open.json` — in-progress bucket only
- `aggregator.db` — operational state only (no history tables)

## Makefile targets

The `Makefile` provides convenient shortcuts for common operations:

| Target | Description |
|--------|-------------|
| `make up` | Start the stack (equivalent to `./up.sh up -d`) |
| `make down` | Stop the stack |
| `make restart`| Restart the aggregator and nginx services |
| `make logs` | Stream logs from all services |
| `make verify` | **Check if nodes in `nodes.yaml` are reachable** |
| `make health` | Check the aggregator API health status |
| `make status` | Show current fleet power and per-node status |
| `make check` | Run both `verify` and `health` checks |
| `make clean-data` | **Wipe all persistent telemetry data** (prompted) |

## Node configuration

| Field | Required | Description |
|-------|----------|-------------|
| `id` | yes | Stable opaque key (used in history; avoid real hostnames) |
| `name` | no | Label on the dashboard (defaults to `id`) |
| `description` | no | Short note — hardware, location, owner, etc. |
| `url` | yes | Base URL — tailnet hostname, public tunnel, or localhost |

See `config/nodes.yaml.example`. `poll_interval_seconds` defaults to `60` (override with `AGGREGATOR_POLL_INTERVAL_SECONDS`).

## Security

**Before going public:** **[SECURITY.md](../SECURITY.md)**.

**Access control:** **[ACCESS-CONTROL.md](../ACCESS-CONTROL.md)**.

On tailnet nodes, set `ALLOWED_IPS` to the aggregator host's Tailscale IP in `deploy/daemon-edge/.env`.

## API

| Endpoint | Auth | Description |
|----------|------|-------------|
| `GET /` | — | Dashboard |
| `GET /api/v1/public/healthz` | — | `ok`, `degraded`, or `recovering` |
| `GET /api/v1/public/aggregate/now` | — | Fleet watts and per-node status |
| `GET /api/v1/public/aggregate/history` | — | Hourly or daily series |
| `GET /api/v1/public/nodes` | — | Configured fleet registry |
| `GET /api/v1/*` | Bearer (if token set) | Same data for programmatic access |

## Administration

See **[ADMIN.md](ADMIN.md)** for detailed guides on:
*   **Host migration** — Moving the dashboard to a new machine.
*   **Backup & Restore** — Keeping your telemetry data safe.
*   **Troubleshooting** — Fixing connectivity and DNS issues.
*   **Node Management** — Adding and removing machines from the fleet.

## Local development (no Docker)

```sh
cd deploy/aggregator/app
pip install -e ".[dev]"
AGGREGATOR_DATA_DIR=/tmp/aggregator-data \
AGGREGATOR_NODES_CONFIG=../config/nodes.yaml \
python -m aggregator
```

## Tests

```sh
cd deploy/aggregator/app
pip install -e ".[dev]"
pytest -v
```

## Environment variables

| Variable | Default | Description |
|----------|---------|-------------|
| `TUNNEL_TOKEN` | — | Cloudflare tunnel run token |
| `AGGREGATOR_PUBLIC_HOSTNAME` | — | Docs only — tunnel ingress hostname |
| `AGGREGATOR_API_TOKEN` | — | Optional partner API auth |
| `AGGREGATOR_LOCAL_DAEMON` | `false` | Poll daemon on this host without nodes.yaml |
| `AGGREGATOR_LOCAL_DAEMON_URL` | `http://host.docker.internal:8088` | Local daemon base URL |
| `AGGREGATOR_LOCAL_DAEMON_ID` | `local` | Node id for local daemon |
| `AGGREGATOR_LOCAL_DAEMON_NAME` | `This machine` | Dashboard label |
| `AGGREGATOR_PROTECT_DASHBOARD` | `false` | Lock dashboard behind token |
| `AGGREGATOR_POLL_INTERVAL_SECONDS` | `60` | Poll interval |
| `AGGREGATOR_ORG_NAME` | `EarthFrame` | Organization name in dashboard header |
| `RATE_LIMIT_RPS` / `RATE_LIMIT_BURST` | `30` / `60` | nginx rate limits |

## Compose overlays

| File | Purpose |
|------|---------|
| `docker-compose.yml` | Base stack |
| `docker-compose.tailnet.yml` | Host network for tailnet polling (via `./up.sh`) |
| `docker-compose.local.yml` | `AGGREGATOR_LOCAL_DAEMON` + `host.docker.internal` |
