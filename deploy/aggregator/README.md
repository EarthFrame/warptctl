# Fleet power aggregator

Service that polls `warpt-power-daemon` endpoints over Cloudflare Tunnel, aggregates power measurements, persists historical rollups, and provides a dashboard and HTTP API.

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

## Quick start

See **[Cloudflare Tunnel setup](../CLOUDFLARE-TUNNEL.md)** for obtaining `TUNNEL_TOKEN` (dashboard, `cloudflared` CLI, or API).

```sh
cd deploy/aggregator
cp .env.example .env
cp config/nodes.yaml.example config/nodes.yaml
# Edit config/nodes.yaml with tunnel URLs for each node
# Edit .env: TUNNEL_TOKEN, AGGREGATOR_PUBLIC_HOSTNAME

docker compose up -d --build
```

Local development (no Docker):

```sh
cd deploy/aggregator/app
pip install -e ".[dev]"
AGGREGATOR_DATA_DIR=/tmp/aggregator-data \
AGGREGATOR_NODES_CONFIG=../config/nodes.yaml \
python -m aggregator
```

## Node configuration

```yaml
nodes:
  - id: rack-a-01
    url: https://node1.example.com
  - id: rack-b-02
    url: https://node2.example.com
poll_interval_seconds: 60
```

Use stable `id` values — never expose raw hostnames. Each `url` is the public tunnel hostname for that node's daemon edge stack.

Whitelist the **aggregator server's egress IP** in each node's `ALLOWED_IPS` ([daemon-edge README](../daemon-edge/README.md)).

## Security

**Before going public:** **[Public deployment security](../SECURITY.md)** (required reading).

**Access control (dashboard, partner API, collaborator tokens):** **[ACCESS-CONTROL.md](../ACCESS-CONTROL.md)**.

Summary:

- Whitelist aggregator egress on every node's `ALLOWED_IPS` — nodes are not for public scraping
- Use opaque node IDs in `nodes.yaml`; never publish per-node URLs
- Set `AGGREGATOR_API_TOKEN` if you need to restrict API access (Bearer auth) — see ACCESS-CONTROL.md for limitations with a public dashboard
- Enable Cloudflare WAF on the aggregator hostname
- Protect `TUNNEL_TOKEN` and `.env`; rotate tokens on leak or staff change

---

## API

| Endpoint | Description |
|----------|-------------|
| `GET /` | Dashboard |
| `GET /api/v1/healthz` | `ok`, `degraded`, or `recovering` |
| `GET /api/v1/aggregate/now` | Current fleet watts and per-node status |
| `GET /api/v1/aggregate/history?granularity=hour&days=7` | Hourly series |
| `GET /api/v1/aggregate/history?granularity=day&days=365` | Daily series |

Optional auth: set `AGGREGATOR_API_TOKEN` and pass `Authorization: Bearer <token>` on `/api/v1/*`. See **[ACCESS-CONTROL.md](../ACCESS-CONTROL.md)** for collaborator issuance, rotation, and the public-dashboard caveat.

## Host migration

1. `docker compose stop aggregator` (seals buckets, flushes data)
2. `rsync -a` the `aggregator-data` volume (or bind-mounted `data/`) to the new host
3. Copy `config/nodes.yaml` and `.env`
4. `docker compose up -d`

Historical data lives in `rollups/` and `events.jsonl` — copy the entire data directory.

## Persistence and recovery

- Every poll is appended to `events.jsonl` with `fsync` before SQLite is updated
- Hourly/daily aggregates are written to **separate immutable files** per bucket
- On startup: validate JSONL tail, quarantine corrupt rollup files, replay unindexed events
- If `aggregator.db` fails integrity check, it is recreated from JSONL + rollup files

Run tests:

```sh
cd deploy/aggregator/app
pip install -e ".[dev]"
pytest -v
```

## Environment variables

| Variable | Default | Description |
|----------|---------|-------------|
| `AGGREGATOR_DATA_DIR` | `/data` | Data directory |
| `AGGREGATOR_NODES_CONFIG` | `/config/nodes.yaml` | Node list |
| `AGGREGATOR_API_TOKEN` | — | Optional API auth |
| `AGGREGATOR_POLL_INTERVAL_SECONDS` | `60` | Poll interval |
| `TUNNEL_TOKEN` | — | Cloudflare tunnel run token — see [Cloudflare Tunnel setup](../CLOUDFLARE-TUNNEL.md) |
