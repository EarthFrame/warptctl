# Deploying Warpt Power

Two supported fleet models:

| Model | When to use | Node setup | Aggregator setup |
|-------|-------------|------------|------------------|
| **Push-first (default)** | HPC, lab, cloud VMs with outbound HTTPS | [`scripts/install.sh`](../scripts/install.sh) + enrollment token | [`aggregator/`](aggregator/) — see **[FLEET-ONBOARDING.md](FLEET-ONBOARDING.md)** |
| **Legacy pull + tunnel** | Nodes cannot initiate outbound HTTPS | [`daemon-edge/`](daemon-edge/) + Cloudflare per node | [`aggregator/`](aggregator/) + `config/nodes.yaml` pull URLs |

Push nodes **do not** run Docker, `cloudflared`, or `daemon-edge` on the compute host. The daemon listens on loopback and POSTs metrics to the aggregator.

## Push-first quick path

**Operator (one host, native Python — recommended for lab/VPC):**

```sh
cd deploy/aggregator
cp .env.example .env
# AGGREGATOR_ADMIN_TOKEN=…   issue enrollment tokens via admin API
./run-local.sh
```

Dashboard at `http://127.0.0.1:8090/`. Put TLS/reverse proxy in front for production (Caddy, nginx, or `docker compose` with cloudflared only).

**Operator (Docker stack — nginx + optional Cloudflare):**

```sh
cd deploy/aggregator
cp .env.example .env
docker compose up -d --build
```

Open the dashboard → **Fleet settings** / **Add node** for install commands.

**Each compute node:**

```sh
make release
sudo ./scripts/install.sh --aggregator "https://power.example.com" --enrollment-token "we_…"
```

Full walkthrough: **[FLEET-ONBOARDING.md](FLEET-ONBOARDING.md)** · Verification: **[FLEET-INTEGRATION.md](FLEET-INTEGRATION.md)**

## Node configuration after install

| File / tool | Purpose |
|-------------|---------|
| `/etc/warpt/config.toml` (or `WARPT_CONFIG`) | Daemon listen address, sample interval, fleet push settings |
| [`scripts/warpt-config`](../scripts/warpt-config) | `get` / `set` keys without reinstall |
| `WARPT_ENROLLMENT_TOKEN` | One-shot join on service start (from issued enrollment) |

See root [README.md](../README.md) **Configuration** for environment overrides.

## Legacy pull + Cloudflare (optional)

Use when the aggregator must **poll** node APIs through public hostnames:

1. **[CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md)** — tunnel tokens and hostnames  
2. **[daemon-edge/README.md](daemon-edge/README.md)** — per-node nginx + `ALLOWED_IPS`  
3. **[aggregator/README.md](aggregator/README.md)** — `config/nodes.yaml` URLs  

Security and access control for this stack: **[SECURITY.md](SECURITY.md)**, **[ACCESS-CONTROL.md](ACCESS-CONTROL.md)**.

## Related components

| Path | Role |
|------|------|
| [`aggregator/`](aggregator/) | Fleet API, dashboard, ingest, optional pull collector |
| [`daemon-edge/`](daemon-edge/) | Legacy: expose loopback daemon via tunnel |
| [`../tray/`](../tray/) | Menu bar app (local + fleet aggregator mode) |
| [`../design/`](../design/) | EarthFrame UI tokens (dashboard + tray) |
