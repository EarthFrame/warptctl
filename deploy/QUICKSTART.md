# Deployment quick start

Get a **public power dashboard** live with minimal setup. Nodes are polled over your **Tailscale tailnet** by default; any reachable URL works in `nodes.yaml`.

**Start here.** Other docs (`CLOUDFLARE-TUNNEL.md`, `SECURITY.md`, `ACCESS-CONTROL.md`) are reference when you need detail.

---

## What you are building

```mermaid
flowchart LR
    subgraph public [Public internet]
        Browser[Browser]
    end
    subgraph aggHost [Aggregator host]
        CF[cloudflared]
        NginxA[nginx]
        Agg[aggregator]
    end
    subgraph tailnet [Tailscale tailnet]
        N1[node-01 daemon-edge]
        N2[node-02 daemon-edge]
    end
    Browser --> CF --> NginxA --> Agg
    Agg -->|http://node-01.ts.net| N1
    Agg -->|http://node-02.ts.net| N2
```

- **One** Cloudflare tunnel — public dashboard only (`deploy/aggregator/`)
- **Per measurement node** — `warpt-power-daemon` + `deploy/daemon-edge/` on the tailnet (no tunnel per node)
- **`config/nodes.yaml`** — list of URLs to poll (tailnet hostnames, `https://` tunnels, localhost, etc.)

---

## Phase 1 — Public dashboard (no nodes yet)

On the machine that will run the aggregator:

### 1. Tailscale

Install Tailscale on this host and every machine you will measure later. Enable MagicDNS in the [admin console](https://login.tailscale.com/admin/dns).

### 2. Aggregator config

```sh
cd deploy/aggregator
./setup.sh
```

Edit **`.env`**:

```sh
TUNNEL_TOKEN=eyJh...    # see ../CLOUDFLARE-TUNNEL.md (aggregator tunnel only)
```

Leave **`config/nodes.yaml`** empty (`nodes: []`) for now.

### 3. Cloudflare tunnel hostname

In Zero Trust, create **one** tunnel for the fleet dashboard. Public hostname → `http://nginx:80` (see [CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md)).

### 4. Start

```sh
./up.sh up -d --build
```

Open `https://power.example.com/` — dashboard loads with 0 kW and no nodes. That is expected.

---

## Phase 2 — Same host measures power (optional)

On the **aggregator host**, run the daemon bound to localhost:

```sh
POWER_DAEMON_ADDR=127.0.0.1:8088 POWER_DAEMON_MASK_HOSTNAME=true ./warpt-power-daemon
```

In **`deploy/aggregator/.env`**:

```sh
AGGREGATOR_LOCAL_DAEMON=true
```

Restart:

```sh
./up.sh up -d --build
```

No `nodes.yaml` entry needed — the aggregator polls `http://127.0.0.1:8088` automatically.

---

## Phase 3 — Add a tailnet node

On **each measurement machine**:

### 1. Daemon on the host

```sh
POWER_DAEMON_ADDR=127.0.0.1:8088 POWER_DAEMON_MASK_HOSTNAME=true ./warpt-power-daemon
```

### 2. daemon-edge

```sh
cd deploy/daemon-edge
cp .env.example .env
```

Edit **`.env`**:

```sh
TAILSCALE_BIND_ADDR=<this machine's tailscale ip -4>
ALLOWED_IPS=<aggregator host's tailscale ip -4>
```

```sh
chmod +x up.sh
./up.sh up -d
```

### 3. Register in nodes.yaml

On the **aggregator host**, edit `deploy/aggregator/config/nodes.yaml`:

```yaml
poll_interval_seconds: 60
nodes:
  - id: node-01
    name: Lab GPU
    url: http://node-01.your-tailnet.ts.net
```

Restart and verify:

```sh
cd deploy/aggregator
./up.sh restart aggregator
./verify-fleet.sh
```

Repeat Phase 3 for each new machine. **No DB reset** — just append and restart.

---

## URL flexibility

`url` in `nodes.yaml` is any base URL the aggregator can reach:

| URL | When to use |
|-----|-------------|
| `http://node-01.your-tailnet.ts.net` | Default — private tailnet |
| `https://node1.example.com` | Public Cloudflare tunnel on that node (`docker-compose.cloudflare.yml`) |
| `http://host.docker.internal:8088` | Dev / bridge network without tailnet overlay |
| *(omit)* + `AGGREGATOR_LOCAL_DAEMON=true` | Co-located daemon on aggregator host |

---

## Compose files (aggregator)

| File | Purpose |
|------|---------|
| `docker-compose.yml` | Base stack (aggregator + nginx + cloudflared) |
| `docker-compose.tailnet.yml` | Host network for aggregator — **included in `./up.sh`** |
| `docker-compose.local.yml` | Auto-poll local daemon — added when `AGGREGATOR_LOCAL_DAEMON=true` |

```sh
./up.sh up -d --build          # normal start
./up.sh logs -f aggregator     # tail logs
./up.sh restart aggregator     # after editing nodes.yaml
```

---

## Compose files (measurement node)

| File | Purpose |
|------|---------|
| `docker-compose.yml` | nginx on `TAILSCALE_BIND_ADDR:80` — **default** |
| `docker-compose.cloudflare.yml` | Optional public URL for that node |

```sh
./up.sh up -d                                    # tailnet only
docker compose -f docker-compose.yml -f docker-compose.cloudflare.yml up -d   # public URL
```

---

## Growing the fleet

| Step | Action |
|------|--------|
| Add node | daemon + daemon-edge on new host → append `nodes.yaml` → `./up.sh restart aggregator` |
| Remove node | Delete entry from `nodes.yaml` → restart (history kept) |
| Move aggregator | Copy `data/` volume, `.env`, `nodes.yaml` to new host |

---

## Troubleshooting

| Symptom | Fix |
|---------|-----|
| Dashboard loads, 0 kW forever | Empty `nodes.yaml` and `AGGREGATOR_LOCAL_DAEMON=false` — expected until Phase 2/3 |
| `verify-fleet` HTTP 403 | Set `ALLOWED_IPS` on the node to the **aggregator's Tailscale IP** |
| `ALLOWED_IPS` correct but still 403 | Old bridge-mode nginx hid client IPs — recreate with `./up.sh down && ./up.sh up -d` (uses host network) |
| Cannot reach `*.ts.net` from aggregator | Use `./up.sh` (includes tailnet overlay), not plain `docker compose up` |
| Local daemon not polled | `AGGREGATOR_LOCAL_DAEMON=true` and daemon on `127.0.0.1:8088` |

---

## Further reading

- [ADMIN.md](aggregator/ADMIN.md) — Host migration, backup/restore, and node management
- [CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md) — tunnel token and hostname setup
- [SECURITY.md](SECURITY.md) — production checklist
- [ACCESS-CONTROL.md](ACCESS-CONTROL.md) — who can reach what
- [aggregator/README.md](aggregator/README.md) — API and data layout
- [daemon-edge/README.md](daemon-edge/README.md) — per-node proxy options
