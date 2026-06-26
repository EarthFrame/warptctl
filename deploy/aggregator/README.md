# Fleet power aggregator

Service that polls `warpt-power-daemon` endpoints over Cloudflare Tunnel, aggregates power measurements, persists historical rollups, and provides a dashboard and HTTP API.

## Quick start

```sh
cd deploy/aggregator
./setup.sh
```

Edit two files:

1. **`config/nodes.yaml`** — your machines (one entry each):

```yaml
nodes:
  - id: gpu-01
    name: Lab GPU server
    description: 8×A100, rack A
    url: https://node1.example.com
```

2. **`.env`** — secrets only:

```sh
TUNNEL_TOKEN=eyJh...          # see ../CLOUDFLARE-TUNNEL.md
AGGREGATOR_API_TOKEN=          # optional: openssl rand -base64 32
```

On **every measurement node**, set `ALLOWED_IPS` in `deploy/daemon-edge/.env` to this host's egress IP (`setup.sh` prints it). That is what keeps nodes private while the dashboard stays public.

```sh
docker compose up -d --build
./verify-fleet.sh
```

Open the dashboard at your Cloudflare hostname (e.g. `https://power.example.com`).

## Architecture

```
Internet → Cloudflare → cloudflared → nginx → FastAPI aggregator
                                                      ↓
                                            polls node tunnel URLs
```

**Data layout** (`/data` volume):

- `events.jsonl` — append-only poll log (source of truth)
- `rollups/hourly/*.json` — sealed hourly buckets (7-day retention)
- `rollups/daily/*.json` — sealed daily buckets (365-day retention)
- `rollups/*/_open.json` — in-progress bucket only
- `aggregator.db` — operational state only (no history tables)

## Node configuration

`config/nodes.yaml` is the fleet registry. Each node needs:

| Field | Required | Description |
|-------|----------|-------------|
| `id` | yes | Stable opaque key (used in history; avoid real hostnames) |
| `name` | no | Label on the dashboard (defaults to `id`) |
| `description` | no | Short note — hardware, location, owner, etc. |
| `url` | yes | `https://` tunnel hostname for that node's daemon-edge |

See `config/nodes.yaml.example` for a 5-node template (add up to 7+ as needed).

`poll_interval_seconds` defaults to `60` and can be overridden with `AGGREGATOR_POLL_INTERVAL_SECONDS` in `.env`.

## Security

**Before going public:** **[Public deployment security](../SECURITY.md)** (required reading).

**Access control:** **[ACCESS-CONTROL.md](../ACCESS-CONTROL.md)**.

Summary:

- Whitelist aggregator egress on every node's `ALLOWED_IPS` — nodes are not for public scraping
- Use opaque node IDs; `name`/`description` are for your dashboard only
- Set `AGGREGATOR_API_TOKEN` to gate the partner API (`/api/v1/*`); the dashboard uses `/api/v1/public/*` and stays public
- Enable Cloudflare WAF on the aggregator hostname
- Protect `TUNNEL_TOKEN` and `.env`; rotate tokens on leak or staff change

---

## API

| Endpoint | Auth | Description |
|----------|------|-------------|
| `GET /` | — | Dashboard |
| `GET /api/v1/public/healthz` | — | `ok`, `degraded`, or `recovering` |
| `GET /api/v1/public/aggregate/now` | — | Fleet watts and per-node status |
| `GET /api/v1/public/aggregate/history` | — | Hourly or daily series |
| `GET /api/v1/public/nodes` | — | Configured fleet registry |
| `GET /api/v1/*` | Bearer (if token set) | Same data for programmatic access |

Optional auth: set `AGGREGATOR_API_TOKEN` and pass `Authorization: Bearer <token>` on `/api/v1/*`.

## Local development (no Docker)

```sh
cd deploy/aggregator/app
pip install -e ".[dev]"
AGGREGATOR_DATA_DIR=/tmp/aggregator-data \
AGGREGATOR_NODES_CONFIG=../config/nodes.yaml \
python -m aggregator
```

## Host migration

1. `docker compose stop aggregator` (seals buckets, flushes data)
2. `rsync -a` the `aggregator-data` volume (or bind-mounted `data/`) to the new host
3. Copy `config/nodes.yaml` and `.env`
4. `docker compose up -d`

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
| `AGGREGATOR_PROTECT_DASHBOARD` | `false` | Lock dashboard behind token |
| `AGGREGATOR_POLL_INTERVAL_SECONDS` | `60` | Poll interval |
| `AGGREGATOR_ORG_NAME` | `EarthFrame` | Organization name in dashboard header |
| `RATE_LIMIT_RPS` / `RATE_LIMIT_BURST` | `30` / `60` | nginx rate limits |
