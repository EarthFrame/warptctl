# Warpt Fleet Aggregator (`warpt-aggregator`)

Centralized service that receives power telemetry pushed by `warptctl` compute nodes, stores historical rollups, and serves an embedded **EarthFrame-branded web dashboard** and REST API.

---

## Architecture

```
Compute nodes (warptctl) --- Outbound HTTPS Ingest ---> Aggregator (:8090)
                                                              │
                                            ┌─────────────────┴─────────────────┐
                                            ▼                                   ▼
                                Embedded Web Dashboard               Database Storage
                              (http://localhost:8090/)            SQLite (default) / Postgres
```

---

## Quick Start

### 1. Run with Docker (Recommended)

```sh
cd aggregator
cp .env.example .env
# Set AGGREGATOR_ADMIN_TOKEN in .env (for issuing node enrollment tokens & fleet admin)
docker compose up -d --build
```
Open **`http://localhost:8090/`** in your browser.

### 2. Run Locally (Native Python)

From the repo root:
```sh
make aggregator-dev
```
Or from this directory:
```sh
pip install -e ".[dev]"
AGGREGATOR_ADMIN_TOKEN=your-admin-token warpt-aggregator
```

---

## Authentication & Security

- **Admin Management (`AGGREGATOR_ADMIN_TOKEN`):** Required for `/api/v1/admin/*` endpoints (issuing node enrollment tokens, rotating node secrets, modifying fleet push policies, and inspecting audit logs). Protected by sliding-window brute-force lockout (5 failed attempts locks out for 15 minutes).
- **Partner Telemetry (`AGGREGATOR_API_TOKEN`):** Optional read-only Bearer token for third-party scripts, monitoring agents, or `warpt-tray` fleet mode to query `/api/v1/*`.
- **IP Allowlisting (`AGGREGATOR_ADMIN_ALLOWED_IPS`):** Optional CIDRs/IPs allowed to reach `/api/v1/admin/*` (e.g. `127.0.0.1,100.64.0.0/10`).
- **Public Dashboard:** Served at `/` using `/api/v1/public/*` without requiring credentials unless `AGGREGATOR_PROTECT_DASHBOARD=true`.

---

## Database Configuration

- **Embedded SQLite (Default):**
  Uses `sqlite:////data/warpt.db`. Zero setup, stores live fleet status, audit events, and rollups (`hourly_rollups`, `daily_rollups`).
- **PostgreSQL / TimescaleDB (Enterprise):**
  Set `AGGREGATOR_DATABASE_URL=postgresql://user:password@hostname:5432/warpt` for high-throughput enterprise clusters and horizontal scaling behind an ALB/ingress.

---

## Enrolling Compute Nodes

### Option A: Server CLI (Zero-Network Administration)
Run directly on the aggregator host without transmitting administrative credentials over the network:
```sh
warpt-aggregator enrollment issue --label "gpu-node-01"
```
Or when running via Docker Compose:
```sh
docker compose exec aggregator warpt-aggregator enrollment issue --label "gpu-node-01"
```
Then run the returned command on the compute node:
```sh
sudo warptctl join --aggregator "https://host:8090" --token "we_..."
```

### Option B: Web Dashboard
1. Open the dashboard at `http://host:8090/` and click the **Add node** tab.
2. Enter your `AGGREGATOR_ADMIN_TOKEN` in the bar at the top (if admin routes are allowed over your network).
3. Click **Issue enrollment token** (returns `we_...`).
4. On the compute node, run:
   ```sh
   sudo warptctl join --aggregator "https://host:8090" --token "we_..."
   ```
The node will immediately appear on the dashboard overview and nodes list.

---

## Server Administration CLI (`warpt-aggregator`)

The `warpt-aggregator` binary provides direct node-local fleet management:

```sh
# Enrollment tokens
warpt-aggregator enrollment issue [--label LABEL] [--node-id ID] [--expires SECS]
warpt-aggregator enrollment list
warpt-aggregator enrollment revoke <TOKEN_ID>

# Compute nodes
warpt-aggregator node list
warpt-aggregator node approve <NODE_ID>
warpt-aggregator node revoke <NODE_ID>
warpt-aggregator node rotate-secret <NODE_ID>
warpt-aggregator node policy <NODE_ID> --interval <SECS> --payload summary|full|window

# Fleet configuration & audit
warpt-aggregator config show
warpt-aggregator config set default_push_interval_secs 30
warpt-aggregator audit --limit 50
```

---

## API Reference

| Endpoint | Method | Auth | Description |
|---|---|---|---|
| `/` | `GET` | Optional | EarthFrame web dashboard |
| `/api/v1/healthz` | `GET` | None | Service liveness probe |
| `/api/v1/readyz` | `GET` | None | Service readiness probe (database connected) |
| `/api/v1/about` | `GET` | None | Service version and vendor metadata |
| `/api/v1/public/aggregate/now` | `GET` | None | Instantaneous fleet power & node list (dashboard) |
| `/api/v1/public/aggregate/history` | `GET` | None | Hourly and daily power series (dashboard) |
| `/api/v1/aggregate/now` | `GET` | Optional Bearer | Partner API: instantaneous fleet power & node list |
| `/api/v1/aggregate/history` | `GET` | Optional Bearer | Partner API: hourly and daily power series |
| `/api/v1/fleet/join` | `POST` | None | One-time join with enrollment token |
| `/api/v1/ingest` | `POST` | Bearer (node secret) | Outbound telemetry push from nodes |
| `/api/v1/fleet/config` | `GET` | Bearer (node secret) | Dynamic push policy and heartbeat |
| `/api/v1/admin/enrollments` | `GET` / `POST` / `DELETE` | Bearer (admin token) | Issue, list, and revoke enrollment tokens |
| `/api/v1/admin/nodes` | `GET` | Bearer (admin token) | List fleet nodes with status & configuration |
| `/api/v1/admin/nodes/{id}` | `PATCH` | Bearer (admin token) | Approve, revoke, or change push policy |
| `/api/v1/admin/nodes/{id}/rotate-secret` | `POST` | Bearer (admin token) | Rotate node push secret |
| `/api/v1/admin/fleet` | `GET` / `PATCH` | Bearer (admin token) | Read and update fleet-wide defaults |
| `/api/v1/admin/audit` | `GET` | Bearer (admin token) | Query structured security audit log |

---

## Testing

```sh
PYTHONPATH=. pytest tests/ -v
```
