# Daemon edge proxy (legacy pull)

> **Default fleet path:** nodes **push** to the aggregator via [`scripts/install.sh`](../../scripts/install.sh) — no Docker on the compute node. Use **daemon-edge** only when the aggregator must **pull** metrics over HTTPS through a Cloudflare tunnel.

nginx in front of a host-run `warpt-power-daemon`. **Default:** listen on the **Tailscale** IP only — no Cloudflare tunnel on measurement nodes.

**Fleet setup:** **[QUICKSTART.md](../QUICKSTART.md)**.

## Security

Review [SECURITY.md](../SECURITY.md) before production.

Set **`ALLOWED_IPS`** to the aggregator host's Tailscale IP (`tailscale ip -4` on the aggregator machine). See [ACCESS-CONTROL.md](../ACCESS-CONTROL.md).

Quick rules:

- Bind `warpt-power-daemon` to `127.0.0.1` only; set `POWER_DAEMON_MASK_HOSTNAME=true`
- Never leave `ALLOWED_IPS` empty on an exposed interface

---

## Prerequisites

1. **warpt-power-daemon on the host** (needs RAPL/NVML):

   ```sh
   POWER_DAEMON_ADDR=127.0.0.1:8088 POWER_DAEMON_MASK_HOSTNAME=true ./warpt-power-daemon
   ```

2. **Tailscale** on this machine with MagicDNS enabled.

## Quick start (tailnet — default)

```sh
cd deploy/daemon-edge
cp .env.example .env
# TAILSCALE_BIND_ADDR=$(tailscale ip -4)
# ALLOWED_IPS=<aggregator host tailscale ip -4>

chmod +x up.sh
./up.sh up -d
```

Register in aggregator `config/nodes.yaml`:

```yaml
nodes:
  - id: node-01
    name: This machine
    url: http://$(hostname).your-tailnet.ts.net
```

## Optional: public URL via Cloudflare

When `nodes.yaml` must use `https://` for this node:

```sh
# .env: TUNNEL_TOKEN=...  (see ../CLOUDFLARE-TUNNEL.md)
docker compose -f docker-compose.yml -f docker-compose.cloudflare.yml up -d
```

## Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `TAILSCALE_BIND_ADDR` | `127.0.0.1` | Host IP nginx binds to (`tailscale ip -4` on tailnet nodes) |
| `ALLOWED_IPS` | empty | Comma-separated tailnet IPs allowed to call the API |
| `DAEMON_UPSTREAM_HOST` | `host.docker.internal` | Host where daemon listens |
| `DAEMON_UPSTREAM_PORT` | `8088` | Daemon port on host |
| `RATE_LIMIT_RPS` | `10` | Requests per second per client IP |
| `RATE_LIMIT_BURST` | `20` | Burst size |
| `TUNNEL_TOKEN` | — | Only for `docker-compose.cloudflare.yml` |

## Verify

From the aggregator host (or any allowed tailnet peer):

```sh
curl -s http://node-01.your-tailnet.ts.net/public/v1/warpt/healthz
curl -s http://node-01.your-tailnet.ts.net/public/v1/warpt/power/metrics | jq .total.watts
```

## Architecture

**Tailnet (default):**

```
Aggregator (tailnet) → nginx:TAILSCALE_BIND_ADDR:80 → host:8088 (warpt-power-daemon)
```

**Optional public URL:**

```
Internet → Cloudflare → cloudflared → nginx → host:8088
```

Only `/public/v1/warpt/*` is proxied; all other paths return 404.

## Troubleshooting

**403 with the correct IP in `ALLOWED_IPS`:** `./up.sh` uses host networking so nginx sees real Tailscale client IPs. If you started nginx with plain `docker compose up` (bridge mode), Docker NAT replaces the client IP with `172.17.0.1` and every request gets 403. Fix: `./up.sh down && ./up.sh up -d`.

## Manual IP bans

Mount a deny rule at `denylist/deny.conf`:

```nginx
deny 203.0.113.99;
```

Reload: `docker compose exec nginx nginx -s reload`
