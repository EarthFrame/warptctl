# Daemon edge proxy (legacy pull)

> **Default fleet path:** nodes **push** to the aggregator via [`scripts/install.sh`](../../scripts/install.sh) — no Docker on the compute node. Use **daemon-edge** only when the aggregator must **pull** metrics over HTTPS through a Cloudflare tunnel.

Docker Compose configuration that places nginx (rate limiting and IP filtering) and Cloudflare Tunnel in front of a `warpt-power-daemon` instance running on the host. The host does not accept inbound connections; traffic enters through the tunnel.

## Security

Review [Public deployment security](../SECURITY.md) before deploying to production.

**Who may reach node APIs:** **[ACCESS-CONTROL.md](../ACCESS-CONTROL.md)** (aggregator-only via `ALLOWED_IPS`; multiple aggregator egress IPs: comma-separated list).

Quick rules:

- Never leave `ALLOWED_IPS` empty on the public internet
- Bind `warpt-power-daemon` to `127.0.0.1` only; set `POWER_DAEMON_MASK_HOSTNAME=true`
- Treat `TUNNEL_TOKEN` like a password; never commit `.env`

---

## Prerequisites

1. **warpt-power-daemon on the host** (not in Docker — needs RAPL/NVML access):

   ```sh
   POWER_DAEMON_ADDR=127.0.0.1:8080 POWER_DAEMON_MASK_HOSTNAME=true ./target/release/warpt-power-daemon
   ```

2. **Cloudflare Tunnel** — see **[Cloudflare Tunnel setup](../CLOUDFLARE-TUNNEL.md)** for how to get `TUNNEL_TOKEN` (dashboard, CLI, or API). Summary:
   - Zero Trust → **Networks** → **Connectors** → **Cloudflare Tunnels** → **Create tunnel** → **Cloudflared**
   - Copy the `eyJh…` token from the install command into `.env` as `TUNNEL_TOKEN`
   - Add a **Public Hostname**: e.g. `node1.example.com` → `http://nginx:80`
   - To retrieve a token later: edit the tunnel in the dashboard, or run `cloudflared tunnel token <TUNNEL-UUID>` after `cloudflared tunnel login`

3. **Aggregator egress IP** (or ops IPs) for `ALLOWED_IPS` in production

## Quick start

```sh
cd deploy/daemon-edge
cp .env.example .env
# Edit .env: set TUNNEL_TOKEN, ALLOWED_IPS, NODE_PUBLIC_HOSTNAME

docker compose up -d
```

## Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `TUNNEL_TOKEN` | — | Cloudflare tunnel run token — see [Cloudflare Tunnel setup](../CLOUDFLARE-TUNNEL.md) |
| `NODE_PUBLIC_HOSTNAME` | — | Public DNS name (documentation) |
| `DAEMON_UPSTREAM_HOST` | `host.docker.internal` | Host where daemon listens |
| `DAEMON_UPSTREAM_PORT` | `8080` | Daemon port on host |
| `ALLOWED_IPS` | empty | Comma-separated IPs/CIDRs; empty = allow all (dev only) |
| `RATE_LIMIT_RPS` | `10` | Requests per second per client IP |
| `RATE_LIMIT_BURST` | `20` | Burst size |

Client IP is taken from `CF-Connecting-IP` when present (traffic via Cloudflare Tunnel).

## Manual IP bans

Edit the denylist volume or mount a file at `denylist/deny.conf`:

```nginx
deny 203.0.113.99;
```

Reload nginx: `docker compose exec nginx nginx -s reload`

## Verify

```sh
curl -s https://node1.example.com/public/v1/warpt/healthz
curl -s https://node1.example.com/public/v1/warpt/power/metrics | jq .total.watts
```

## Architecture

```
Internet → Cloudflare → cloudflared → nginx → host:8080 (warpt-power-daemon)
```

Only `/public/v1/warpt/*` is proxied; all other paths return 404.

## Security

See **[Public deployment security](../SECURITY.md)** for the full production checklist and **[ACCESS-CONTROL.md](../ACCESS-CONTROL.md)** for who may reach node APIs. Critical items for this stack:

- **`ALLOWED_IPS`** — whitelist aggregator egress IP(s) only; comma-separate multiple aggregators; empty allowlist is dev-only
- **`RATE_LIMIT_RPS`** — tune to poll interval; blocks scraping and abuse
- **Path filter** — Prometheus, `/docs`, and OpenAPI are not exposed
- **Denylist** — `denylist/deny.conf` for emergency IP blocks
- **Daemon bind** — upstream must be `127.0.0.1`, not `0.0.0.0`, so nginx cannot be bypassed
