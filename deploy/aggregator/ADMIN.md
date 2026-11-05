# Aggregator administration & server lockdown

This guide covers operational tasks, port architecture, and zero-network administration for the fleet power aggregator.

---

## 1. Port architecture & network lockdown

The aggregator runs on **port `8090`** (pairing with `warptctl daemon` on `8088`), leaving port `8000` and `8080` free of development conflicts.

### Recommended lockdown posture (zero network administration)

For maximum security when hosting the aggregator on your server:

```
Public / Remote Network ---> [Port 80/443 (Nginx)] ---> Aggregator (Port 8090)
                                 │
                                 ├──> / (Dashboard) ................... ALLOWED (Public)
                                 ├──> /api/v1/public/* ................ ALLOWED (Public)
                                 ├──> /api/v1/fleet/join & /ingest .... ALLOWED (Node Telemetry)
                                 └──> /api/v1/admin/* ................. BLOCKED (403 Forbidden)
                                                                            │
Aggregator Server Node (CLI Only) ──────────────────────────────────────────┘
  • Execute directly against local database (no HTTP / zero network exposure)
```

1. **Edge Nginx blocks `/api/v1/admin/`**:
   The default Nginx configuration (`nginx/templates/default.conf.template`) includes an explicit rejection:
   ```nginx
   location /api/v1/admin/ {
       return 403 "Admin access is disabled over the network. Use the server CLI.\n";
   }
   ```
   All administrative routes are completely severed from the network. Attackers or internet scanners cannot brute-force, probe, or interact with admin endpoints.

2. **Loopback interface binding (native/systemd)**:
   In `/etc/warpt/aggregator.env`, configure:
   ```sh
   AGGREGATOR_HOST=127.0.0.1
   AGGREGATOR_PORT=8090
   ```
   The aggregator listens only on loopback (`127.0.0.1`). If you ever need to access the web UI from your laptop, connect via an encrypted SSH tunnel rather than exposing the port:
   ```bash
   ssh -N -L 8090:127.0.0.1:8090 user@your-server
   ```
   Then open `http://localhost:8090/` in your local browser.

3. **Application IP filtering**:
   In `.env`:
   ```sh
   AGGREGATOR_ADMIN_ALLOWED_IPS=127.0.0.1,::1
   ```
   Even if the reverse proxy is bypassed or misconfigured, the FastAPI application itself enforces that admin endpoints reject any traffic originating outside loopback with `403 Forbidden`.

---

## 2. Zero-network administration via server CLI

All administrative actions can be executed **locally on the server node** using the `warpt-aggregator` CLI. It talks directly to the local SQLite database and `meta.json` without sending tokens or credentials across the network.

### Invocation methods

* **Native / Systemd hosts:**
  ```bash
  warpt-aggregator <command>
  # Or with custom data directory:
  warpt-aggregator --data-dir /var/lib/warpt-aggregator <command>
  ```

* **Docker Compose hosts:**
  Run inside the container:
  ```bash
  docker compose exec aggregator warpt-aggregator <command>
  ```
  Or use the built-in `Makefile` shortcuts from `deploy/aggregator/`:
  ```bash
  make token LABEL="lab-gpu-01"
  make tokens
  make nodes
  make audit
  make config
  ```

---

### Command reference

#### Issue a join enrollment token

Issue a single-use enrollment token for an onboarding compute node:
```bash
# Standard one-time token (valid for 24 hours):
warpt-aggregator enrollment issue --label "rack-a-01"

# Pin token strictly to a specific node ID:
warpt-aggregator enrollment issue --label "rack-a-01" --node-id "gpu-node-01"

# Custom expiration (e.g. 2 hours = 7200s):
warpt-aggregator enrollment issue --label "temporary" --expires 7200
```
Outputs:
```text
=================================================================
                 NEW FLEET ENROLLMENT TOKEN
=================================================================
Token:            we_4NORuShw1er8FdLby9b4MIgAK2yetwQl
Token ID:         enr-ffc3d0fd2446
Label:            rack-a-01
Reserved Node ID: gpu-node-01
Expires:          2026-11-06 06:39:03 UTC
Max Uses:         1
-----------------------------------------------------------------
Run on the target compute node:
  sudo warptctl join --aggregator http://<host>:8090 --token we_4NORuShw1er8FdLby9b4MIgAK2yetwQl
=================================================================
```

#### List & revoke enrollment tokens

```bash
# List all tokens:
warpt-aggregator enrollment list

# Output raw JSON:
warpt-aggregator enrollment list --json

# Revoke an unused or compromised token:
warpt-aggregator enrollment revoke enr-ffc3d0fd2446
```

#### Manage fleet nodes

```bash
# List all registered nodes, connection status, current power, and last seen:
warpt-aggregator node list

# Approve a pending node (if AGGREGATOR_REQUIRE_NODE_APPROVAL is enabled):
warpt-aggregator node approve gpu-node-01

# Revoke a node (blocks any future push ingest):
warpt-aggregator node revoke compromised-node-01

# Rotate push secret for a node:
warpt-aggregator node rotate-secret gpu-node-01

# Update push policy for a node (e.g. push every 30 seconds):
warpt-aggregator node policy gpu-node-01 --interval 30 --payload summary
```

#### Inspect & update fleet settings

```bash
# View active fleet settings:
warpt-aggregator config show

# Update fleet settings:
warpt-aggregator config set default_push_interval_secs 30
warpt-aggregator config set require_node_approval true
```

#### Inspect administrative audit log

View a full timestamped audit trail of all CLI and API administrative mutations:
```bash
# View last 50 audit entries:
warpt-aggregator audit

# View with detailed payload:
warpt-aggregator audit --limit 20 -v
```

---

## 3. Host migration

To move the aggregator dashboard and all its history to a new machine:

### 1. Prepare the destination
On the new host, clone the repository and ensure Docker is installed.

```bash
git clone <repo-url>
cd deploy/aggregator
./setup.sh
```

### 2. Stop the current aggregator
Stopping the service ensures that all in-memory metrics are flushed to disk and hourly/daily buckets are sealed.

```bash
# On the OLD host
cd deploy/aggregator
make down
```

### 3. Transfer data and config
Transfer the telemetry data and your configuration files:

```bash
# Example using rsync from the OLD host to the NEW host
rsync -a .env config/nodes.yaml data/ user@new-host:/path/to/warpt-daemon/deploy/aggregator/
```

### 4. Update networking
*   **Tailscale:** Ensure the new host is logged into Tailscale and has access to the nodes listed in `nodes.yaml`.
*   **Cloudflare:** If using a Cloudflare Tunnel, update the tunnel connector in Zero Trust to point to the new host.

### 5. Start on the new host
```bash
# On the NEW host
cd deploy/aggregator
make up
make check
```

---

## 4. Backup and restore

The aggregator is designed to be "crash-safe" and uses an append-only event log as the source of truth.

*   **Source of truth:** `/data/events.jsonl`
*   **Aggregated history:** `/data/rollups/`
*   **Operational state & audit log:** `/data/warpt.db` (Rebuilt from `events.jsonl` on startup if corrupted)

### Simple backup
```bash
tar -czf aggregator-backup-$(date +%F).tar.gz deploy/aggregator/data/
```

---

## 5. Troubleshooting connectivity

If nodes are appearing as "Unreachable" on the dashboard:

1.  **Run verification:** Use `make verify` to see specific error messages for each node.
2.  **Check Tailscale:** Run `tailscale status` to ensure the aggregator can see the node's Tailscale IP.
3.  **Check Node Access:** Ensure the node's `ALLOWED_IPS` includes the aggregator's Tailscale IP.
4.  **Check Port:** Verify the aggregator is running on port `8090` and the node daemon is running on port `8088`.
