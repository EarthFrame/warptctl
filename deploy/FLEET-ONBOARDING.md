# Fleet onboarding (push-first)

Deployment index: **[README.md](README.md)** in this directory.

Self-hosted **Warpt Power** fleets use outbound **push** from each node’s daemon to one aggregator. Each node joins with a **per-node enrollment token** issued by the aggregator admin API—there is no shared site-wide join secret.

## 1. Start the aggregator

**Docker (recommended):**

```sh
cd aggregator
cp .env.example .env   # set AGGREGATOR_ADMIN_TOKEN
docker compose up -d --build
```

**Native (local Python):**

```sh
make aggregator-dev
```

Open the dashboard at `http://localhost:8090/` or your public domain.

## 2. Issue an enrollment token

Dashboard **Add node** tab (paste **Admin API token (`AGGREGATOR_ADMIN_TOKEN`)** in the top bar), or via curl:

```sh
curl -s -X POST "http://localhost:8090/api/v1/admin/enrollments" \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"label":"rack-a-01","reserved_node_id":"rack-a-01","expires_in_secs":86400,"max_uses":1}'
```

| Admin action | API |
|--------------|-----|
| Issue token | `POST /api/v1/admin/enrollments` |
| List / revoke unused | `GET` / `DELETE /api/v1/admin/enrollments/{token_id}` |
| Revoke node (stop push) | `PATCH /api/v1/admin/nodes/{id}` → `"status":"revoked"` |
| Rotate push secret | `POST /api/v1/admin/nodes/{id}/rotate-secret` |
| Expire push secret at time | `PATCH` node → `"secret_expires_at": <unix>` or `null` |
| Inspect audit log | `GET /api/v1/admin/audit` |

*Security notice:* Admin endpoints enforce rate-limited brute-force protection (5 failed attempts locks out for 15 minutes) and optional network allowlisting via `AGGREGATOR_ADMIN_ALLOWED_IPS`.

## 3. Enroll a node

On the compute node:

```sh
# If warptctl is already installed:
sudo warptctl join --aggregator "https://power.example.com" --token "we_..."

# Or install from source and join in one step:
sudo ./scripts/install.sh --aggregator "https://power.example.com" --enrollment-token "we_..."
```

The installer writes `/etc/warpt/config.toml` (restricted file mode `0640`, group `warpt-power-daemon`), installs the binary, and joins the fleet. Local API: `http://127.0.0.1:8088`.

**Docker / Nextflow:** `POWER_DAEMON_URL=http://host.docker.internal:8088` (Docker Desktop).

**Runtime tuning:** `sudo warpt-config set fleet.push_interval_secs 120` or edit config and restart.

### Granularity layers

| Layer | Control | Notes |
|-------|---------|--------|
| Local sampling | `daemon.sample_interval_ms` | Hardware read cadence |
| Push cadence | `fleet.push_interval_secs` | ≥ aggregator min |
| Payload | `fleet.push_payload` | `summary` / `full` / `window` |
| Remote policy | Dashboard **Nodes** | `desired_*` via `/fleet/config` |
| History | Aggregator | Hourly/daily rollups unchanged |

## 4. Verify

Dashboard **Overview** / **Nodes** within one push interval. See **[FLEET-INTEGRATION.md](FLEET-INTEGRATION.md)**.

## Legacy pull mode (optional)

Tunnel + `nodes.yaml` for nodes that cannot push outbound HTTPS. See **[CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md)**.
