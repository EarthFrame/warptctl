# Fleet power aggregator

Service that aggregates **Warpt Power** measurements from fleet nodes. The default path is **push-first**: each node’s daemon registers via join and POSTs to `/api/v1/ingest`. Optional **legacy pull** polling still reads `config/nodes.yaml` tunnel URLs.

**Onboarding:** see **[../FLEET-ONBOARDING.md](../FLEET-ONBOARDING.md)** (two-command flow: aggregator up + `scripts/install.sh` on nodes). Per-node Cloudflare stacks are **optional** — see **[../CLOUDFLARE-TUNNEL.md](../CLOUDFLARE-TUNNEL.md)**.

## Architecture (push-first)

```
Compute nodes (daemon) --HTTPS push--> Aggregator (FastAPI + dashboard)
Optional: pull collector ----poll----> tunnel URLs in nodes.yaml
```

**Data layout** (`/data` volume):

- `events.jsonl` — append-only poll log (source of truth)
- `rollups/hourly/*.json` — sealed hourly buckets (7-day retention)
- `rollups/daily/*.json` — sealed daily buckets (365-day retention)
- `rollups/*/_open.json` — in-progress bucket only
- `aggregator.db` — operational state only (no history tables)

## Quick start (push fleet)

**Native on the aggregator host (recommended for lab / private network):**

```sh
cd deploy/aggregator
cp .env.example .env
# Set AGGREGATOR_ADMIN_TOKEN — issue enrollment tokens via admin API / dashboard
./run-local.sh
```

**Docker (optional nginx + Cloudflare):**

```sh
cd deploy/aggregator
cp .env.example .env
docker compose up -d --build
```

On each compute node (from repo checkout):

```sh
make release
sudo ../../scripts/install.sh --aggregator "https://YOUR_HOST" --enrollment-token "we_…"
```

Dashboard tabs: **Overview**, **Nodes**, **Add node**, **Fleet settings**, **Legacy pull**.

Local development (no Docker):

```sh
cd aggregator
pip install -e ".[dev]"
AGGREGATOR_DATA_DIR=/tmp/aggregator-data \
AGGREGATOR_ADMIN_TOKEN=admin \
warpt-aggregator
```

### Legacy tunnel quick start

See **[Cloudflare Tunnel setup](../CLOUDFLARE-TUNNEL.md)** for `TUNNEL_TOKEN` and pull-only `nodes.yaml` setup.

```sh
cd deploy/aggregator
cp .env.example .env
cp config/nodes.yaml.example config/nodes.yaml
docker compose up -d --build
```

## Node configuration (legacy pull)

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

**Before going public:** **[Public deployment security](../SECURITY.md)** (required reading). Push-first and legacy pull checklists are both covered.

**Access control (dashboard, partner API, join/ingest):** **[ACCESS-CONTROL.md](../ACCESS-CONTROL.md)**.

Summary:

- **Push nodes:** daemon on loopback; protect enrollment tokens and `node_secret`; HTTPS to aggregator
- **Legacy pull:** whitelist aggregator egress on every node's `ALLOWED_IPS` — nodes are not for public scraping
- Use opaque node IDs; never publish per-node tunnel URLs in public docs
- Set `AGGREGATOR_ADMIN_TOKEN` for admin API (issuing tokens, policy, audits) and optional `AGGREGATOR_API_TOKEN` for tray fleet mode — see ACCESS-CONTROL.md
- Enable Cloudflare WAF on the aggregator hostname when using a public tunnel edge
- Protect enrollment tokens, admin tokens, and `.env`; rotate on leak or staff change

---

## API

| Endpoint | Description |
|----------|-------------|
| `GET /` | Dashboard |
| `GET /api/v1/healthz` | `ok`, `degraded`, or `recovering` |
| `GET /api/v1/aggregate/now` | Current fleet watts and per-node status |
| `GET /api/v1/aggregate/history?granularity=hour&days=7` | Hourly series |
| `GET /api/v1/aggregate/history?granularity=day&days=365` | Daily series |
| `POST /api/v1/fleet/join` | Register node (enrollment token; anti-hijack protected) |
| `POST /api/v1/ingest` | Node push (Bearer node secret) |
| `GET /api/v1/fleet/config` | Remote policy for daemon |
| `GET/PATCH /api/v1/admin/fleet` | Fleet defaults (admin token) |
| `GET/PATCH /api/v1/admin/nodes/{id}` | Approve / revoke / policy / `secret_expires_at` |
| `POST /api/v1/admin/nodes/{id}/rotate-secret` | New `node_secret` (one-time response) |
| `GET/POST/DELETE /api/v1/admin/enrollments` | Per-node enrollment tokens (issue / list / revoke) |
| `GET /api/v1/admin/audit` | Query structured administrative audit log |

Optional auth: set `AGGREGATOR_API_TOKEN` for partner access on `/api/v1/*` or `AGGREGATOR_ADMIN_TOKEN` for admin access. See **[ACCESS-CONTROL.md](../ACCESS-CONTROL.md)** for details.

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
cd aggregator
pip install -e ".[dev]"
pytest -v
```

## Environment variables

| Variable | Default | Description |
|----------|---------|-------------|
| `TUNNEL_TOKEN` | — | Cloudflare tunnel run token |
| `AGGREGATOR_PUBLIC_HOSTNAME` | — | Docs only — tunnel ingress hostname |
| `AGGREGATOR_ADMIN_TOKEN` | — | Admin API and enrollment management auth |
| `AGGREGATOR_ADMIN_ALLOWED_IPS` | — | Optional IP/CIDR allowlist for admin endpoints |
| `AGGREGATOR_API_TOKEN` | — | Optional read-only partner API auth |
| `AGGREGATOR_LOCAL_DAEMON` | `false` | Poll daemon on this host without nodes.yaml |
| `AGGREGATOR_LOCAL_DAEMON_URL` | `http://host.docker.internal:8088` | Local daemon base URL |
| `AGGREGATOR_LOCAL_DAEMON_ID` | `local` | Node id for local daemon |
| `AGGREGATOR_LOCAL_DAEMON_NAME` | `This machine` | Dashboard label |
| `AGGREGATOR_PROTECT_DASHBOARD` | `false` | Lock dashboard behind token |
| `AGGREGATOR_POLL_INTERVAL_SECONDS` | `60` | Poll interval |
| `AGGREGATOR_MIN_PUSH_INTERVAL_SECS` | `5` | Push floor |
| `AGGREGATOR_DEFAULT_PUSH_INTERVAL_SECS` | `60` | Default at join |
| `AGGREGATOR_DEFAULT_PUSH_PAYLOAD` | `summary` | `summary` / `full` / `window` |
| `AGGREGATOR_REQUIRE_NODE_APPROVAL` | `false` | Hold new nodes pending |
| `TUNNEL_TOKEN` | — | Cloudflare tunnel run token — see [Cloudflare Tunnel setup](../CLOUDFLARE-TUNNEL.md) |
