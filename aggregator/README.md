# Warpt Fleet Aggregator (`warpt-aggregator`)

Centralized service that receives power telemetry pushed by `warptctl` compute nodes, stores historical rollups, and serves an embedded **EarthFrame-branded web dashboard** and REST API.

---

## Architecture

```
Compute nodes (warptctl) --- Outbound HTTPS Ingest ---> Aggregator (:8000)
                                                              │
                                            ┌─────────────────┴─────────────────┐
                                            ▼                                   ▼
                                Embedded Web Dashboard               Database Storage
                              (http://localhost:8000/)            SQLite (default) / Postgres
```

---

## Quick Start

### 1. Run with Docker (Recommended)

```sh
cd aggregator
cp .env.example .env
# Set AGGREGATOR_API_TOKEN in .env (for issuing node enrollment tokens)
docker compose up -d --build
```
Open **`http://localhost:8000/`** in your browser.

### 2. Run Locally (Native Python)

From the repo root:
```sh
make aggregator-dev
```
Or from this directory:
```sh
pip install -e ".[dev]"
warpt-aggregator
```

---

## Database Configuration

- **Embedded SQLite (Default):**
  Uses `sqlite:////data/warpt.db`. Zero setup, stores both live fleet status and rollups (`hourly_rollups`, `daily_rollups`).
- **PostgreSQL / TimescaleDB (Enterprise):**
  Set `AGGREGATOR_DATABASE_URL=postgresql://user:password@hostname:5432/warpt` for high-throughput enterprise clusters and horizontal scaling behind an ALB/ingress.

---

## Enrolling Compute Nodes

1. Open the dashboard at `http://host:8000/` and click the **Add node** tab.
2. Enter your `AGGREGATOR_API_TOKEN` in the bar at the top.
3. Click **Issue enrollment token** (returns `we_...`).
4. On the compute node, run:
   ```sh
   sudo warptctl join --aggregator "https://host:8000" --token "we_..."
   ```
The node will immediately appear on the dashboard overview and nodes list.

---

## API Reference

| Endpoint | Method | Auth | Description |
|---|---|---|---|
| `/` | `GET` | Optional | EarthFrame web dashboard |
| `/api/v1/healthz` | `GET` | None | Service liveness probe |
| `/api/v1/readyz` | `GET` | None | Service readiness probe (database connected) |
| `/api/v1/about` | `GET` | None | Service version and vendor metadata |
| `/api/v1/aggregate/now` | `GET` | None | Instantaneous fleet power & node list |
| `/api/v1/aggregate/history` | `GET` | None | Hourly and daily power series |
| `/api/v1/fleet/join` | `POST` | None | One-time join with enrollment token |
| `/api/v1/ingest` | `POST` | Bearer (node) | Outbound telemetry push from nodes |
| `/api/v1/fleet/config` | `GET` | Bearer (node) | Dynamic push policy and heartbeat |
| `/api/v1/admin/*` | Multiple | Bearer (admin) | Issue tokens, manage nodes, fleet defaults |

---

## Testing

```sh
PYTHONPATH=. pytest tests/ -v
```
