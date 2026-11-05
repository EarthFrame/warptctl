# Public deployment security

Security requirements and operational guidance for exposing warpt-power-daemon and the fleet aggregator on the public internet.

This document is not legal advice. Consult your security and legal teams regarding compliance and incident-response obligations.

---

## Deployment models

| Model | Node exposure | Primary secrets |
|-------|---------------|-----------------|
| **Push-first (default)** | Loopback only; outbound HTTPS ingest | Per-node enrollment tokens, `node_secret`, `AGGREGATOR_ADMIN_TOKEN`, optional `AGGREGATOR_API_TOKEN` |
| **Legacy pull + tunnel** | Public hostname via Cloudflare + `ALLOWED_IPS` | `TUNNEL_TOKEN`, aggregator egress IP allowlists |

Push-first checklist (before production):

- [ ] Daemon binds **`127.0.0.1`** (or documented docker-bridge policy only)
- [ ] `mask_hostname = true` in `/etc/warpt/config.toml` when hostnames must not leave the node
- [ ] `AGGREGATOR_ADMIN_TOKEN` set; enrollment tokens issued only via admin API
- [ ] Enrollment tokens expire (`expires_in_secs`); revoke unused tokens promptly
- [ ] `/etc/warpt/config.toml` file permissions **0640**, owned by root:`warpt-power-daemon`
- [ ] Optional: configure `AGGREGATOR_ADMIN_ALLOWED_IPS` to restrict admin API to private IPs/mesh
- [ ] HTTPS on aggregator public URL; rate-limit ingest if exposed to open internet

See **[FLEET-ONBOARDING.md](FLEET-ONBOARDING.md)** and **[ACCESS-CONTROL.md](ACCESS-CONTROL.md)** for join/ingest auth. Legacy tunnel items below apply only to **pull** nodes.

---

## What you are protecting

| Asset | Risk if compromised |
|-------|------------------------|
| **Origin infrastructure** | Attackers map your network, pivot to internal systems |
| **Per-node APIs** | Scraping, abuse, spoofed readings, resource exhaustion |
| **Tunnel tokens / API secrets** | Anyone can impersonate your connector or API |
| **Aggregate data integrity** | Public mistrust if published numbers are wrong or manipulated |
| **Privacy** | Hostnames, IPs, or facility details leak through metrics |

The objective is to publish aggregate power data without disclosing hostnames, IP addresses, or internal infrastructure details.

---

## Production checklist (required)

Complete every item before going public.

### Host and daemon

- [ ] `warpt-power-daemon` binds to **`127.0.0.1` only** on push nodes — never `0.0.0.0` unless you intentionally expose the local API
- [ ] `POWER_DAEMON_MASK_HOSTNAME=true` or `mask_hostname = true` in config when hostnames must not appear in API responses
- [ ] Daemon runs as a **dedicated unprivileged user** (not root)
- [ ] Host OS and Docker images are **patched regularly**
- [ ] No inbound firewall rules for HTTP/HTTPS on push nodes (outbound ingest only)

### daemon-edge (legacy pull per node)

- [ ] `ALLOWED_IPS` is **set** — never leave empty in production (empty = allow all)
- [ ] `ALLOWED_IPS` includes **only** the aggregator egress IP and explicit ops IPs/CIDRs
- [ ] `RATE_LIMIT_RPS` / `RATE_LIMIT_BURST` tuned for expected poll interval (see below)
- [ ] `TUNNEL_TOKEN` stored in `.env` only — **never committed to git**
- [ ] One tunnel (or hostname) per node where possible — limits blast radius of token leak
- [ ] Verify only `/public/v1/warpt/*` is reachable; other paths return 404

### Aggregator

- [ ] **Lockdown mode:** block `/api/v1/admin/*` at edge proxy (Nginx) and manage exclusively via server CLI (`warpt-aggregator`)
- [ ] **Push fleet:** `AGGREGATOR_ADMIN_TOKEN` set; enrollment tokens not committed to git
- [ ] **Push fleet:** optional `AGGREGATOR_ADMIN_ALLOWED_IPS` set for admin network filtering
- [ ] **Port standardization:** aggregator on port `8090`; node daemon on `8088`
- [ ] **Pull fleet (legacy):** `nodes.yaml` uses **stable opaque IDs** (`rack-a-01`), not real hostnames
- [ ] **Pull fleet:** every node URL in `nodes.yaml` uses **HTTPS** tunnel hostnames
- [ ] **Pull fleet:** aggregator host egress IP is whitelisted on **all** nodes' `ALLOWED_IPS`
- [ ] `TUNNEL_TOKEN` in `.env` only, not in git
- [ ] Decide consciously: public dashboard/API vs token auth (see [API authentication](#api-authentication))
- [ ] `data/` volume permissions restrict read/write to the aggregator user/container

### Cloudflare

- [ ] Domain uses Cloudflare DNS; **TLS full (strict)** at the edge
- [ ] **WAF** enabled on public hostnames (free plan includes basic rules)
- [ ] Review **Security → Bots** settings; consider blocking definite bots on node endpoints
- [ ] Tunnel tokens rotated after any suspected leak (dashboard → **Refresh token**)
- [ ] Cloudflare account protected with **2FA**; least-privilege team members

### Secrets and access

- [ ] `.env` files in `.gitignore`; use a secrets manager in production if available
- [ ] SSH access to hosts: key-only, no password auth, bastion or VPN for admin
- [ ] Separate Cloudflare API tokens per automation job (minimal permissions)
- [ ] Document who can access tunnel tokens and production `.env` files

### Monitoring

- [ ] Alert on sustained `403` / `429` spikes (attack or misconfigured aggregator IP)
- [ ] Alert on `cloudflared` / nginx / aggregator container restarts
- [ ] Alert on aggregator `healthz` status `degraded` or `recovering`
- [ ] Log retention policy defined (avoid logging sensitive tokens)

---

## Architecture and trust boundaries

```
Public internet
      │
      ▼
 Cloudflare edge (TLS, WAF, DDoS)
      │
      ▼
 cloudflared (outbound only — no open ports on origin)
      │
      ▼
 nginx (rate limit, IP filter on nodes, path filter)
      │
      ▼
 warpt-power-daemon (localhost)  OR  FastAPI aggregator
```

**Trust assumptions:**

- Cloudflare correctly terminates TLS and sets `CF-Connecting-IP` on tunnel traffic
- nginx on daemon-edge is the **only** gate for per-node IP policy
- The aggregator is the **only** system that should poll node APIs in production
- Published fleet totals come only from the aggregator, not raw node URLs

---

## Per-node API lockdown (daemon-edge)

Individual node endpoints are **not** intended for public scraping. They exist so the aggregator can poll them.

### IP allowlisting (`ALLOWED_IPS`)

Set the aggregator server's **stable egress IP** on every node:

```sh
# deploy/daemon-edge/.env
ALLOWED_IPS=203.0.113.50
```

If the aggregator runs behind NAT with a changing IP, use a **static egress** (fixed VPS, Cloud NAT with reserved IP, or similar). Do not deploy production without a known aggregator IP.

Optional: add ops / break-glass IPs:

```sh
ALLOWED_IPS=203.0.113.50,198.51.100.0/24
```

Client IP is read from `CF-Connecting-IP` when traffic arrives via Cloudflare Tunnel.

### Rate limiting

Default `10 r/s` per client IP is a starting point. Tune from poll interval:

| Poll interval | Suggested `RATE_LIMIT_RPS` | Notes |
|---------------|--------------------------|-------|
| 60s | `2`–`5` | One poll per minute + headroom |
| 30s | `5`–`10` | |
| Dev / empty allowlist | `10` | Only when `ALLOWED_IPS` is empty locally |

Set `RATE_LIMIT_BURST` to 2–3× RPS for short bursts.

### Path exposure

nginx proxies **only** `/public/v1/warpt/*`. Prometheus, OpenAPI, and `/docs` are **not** exposed through daemon-edge. Do not widen this without a threat review.

### Manual bans

For abusive IPs that still pass Cloudflare (e.g. allowlisted aggregator misused):

```nginx
# denylist/deny.conf
deny 203.0.113.99;
```

```sh
docker compose exec nginx nginx -s reload
```

### Denylist empty allowlist in production

**`ALLOWED_IPS` empty means allow all.** This is for local development only. Treat an empty allowlist in production as a **severity-1 misconfiguration**.

---

## Aggregator security

The aggregator is **intentionally public** — it publishes company-wide totals. Still harden it.

### What the public should see

- Fleet total watts and historical charts
- Opaque node IDs (`rack-a-01`) and up/down status
- **Not** real hostnames, internal IPs, or per-node URLs

### API authentication

See **[ACCESS-CONTROL.md](ACCESS-CONTROL.md)** for the full access model, collaborator token workflow, and the known gap between a public dashboard and token-gated `/api/v1/*`.

| Mode | When to use |
|------|-------------|
| **No token** (default) | Public transparency dashboard; data is non-sensitive aggregates |
| **`AGGREGATOR_API_TOKEN` set** | Restrict programmatic API access; see ACCESS-CONTROL.md — today this breaks the public dashboard unless the whole site is locked |

Generate a strong token:

```sh
openssl rand -base64 32
```

```sh
# deploy/aggregator/.env
AGGREGATOR_API_TOKEN=your-long-random-token
AGGREGATOR_PROTECT_DASHBOARD=false   # true to require token on / as well
```

Use HTTPS only (enforced by Cloudflare). Never send tokens over plain HTTP.

**Note:** Bearer token auth is a simple shared secret — adequate for basic access control. For partner integrations or compliance requirements, plan OAuth/API keys in a future revision.

### Rate limiting (public edge)

Aggregator nginx defaults (`30 r/s`) suit a public dashboard. Lower if you see abuse; raise only with monitoring.

### Polling credentials

The aggregator needs **no secrets** to poll nodes if node `ALLOWED_IPS` is correct. Do not add API keys to node URLs in `nodes.yaml` unless you implement them in nginx — secrets in URLs end up in logs and config backups.

### Data at rest

The `data/` volume contains operational history. Restrict host filesystem permissions. Encrypt backups at rest if your policy requires it. Copying `data/` for migration should use encrypted transport (`rsync` over SSH, etc.).

---

## Cloudflare hardening

See also [CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md) for token handling.

### Tunnel tokens

- A tunnel token grants **connector access** for that tunnel. Treat like a root password.
- Store in `.env` on the host only; restrict file mode `chmod 600 .env`
- **Rotate** via Zero Trust → tunnel → **Refresh token** if:
  - Token appeared in logs, tickets, or chat
  - Employee with access leaves
  - CI/CD pipeline may have leaked it
- Prefer **one tunnel per service/host** so rotation limits exposure

### WAF and DDoS

On each public hostname in Cloudflare:

1. **Security → WAF** — enable managed rules (OWASP core ruleset where available)
2. **Security → Bots** — consider blocking or challenging definite bots on `node*.example.com` (aggregator polls are server-side and unaffected)
3. **SSL/TLS** — mode **Full (strict)** if you add origin certificates later; with tunnel-to-nginx HTTP inside Docker, **Full** is typical

### Optional: Cloudflare Access (Zero Trust)

For **admin-only** hostnames (not the public aggregator dashboard), you can put **Cloudflare Access** in front of a hostname to require SSO. This is optional for the public transparency use case but useful for:

- Staging environments
- Internal ops dashboards on the same zone

Do **not** put Access in front of node APIs unless the aggregator can authenticate (it cannot today) — use `ALLOWED_IPS` instead.

### API tokens for automation

When using the Cloudflare API ([CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md)):

- Create **dedicated tokens** with minimum permissions (Tunnel Edit + DNS Edit only)
- Never use the Global API Key
- Rotate tokens on schedule

---

## Host and container hardening

### warpt-power-daemon

```sh
POWER_DAEMON_ADDR=127.0.0.1:8088 \
POWER_DAEMON_MASK_HOSTNAME=true \
./target/release/warpt-power-daemon
```

- **127.0.0.1** prevents bypassing nginx by hitting the host port directly
- **MASK_HOSTNAME** removes hostname from JSON responses

### Docker

- Pin image digests or minor versions in production (`nginx:1.27-alpine`, not `latest`)
- `docker compose pull` and restart on a **patch schedule**
- Do not mount the Docker socket into these stacks
- Run `cloudflared` and `nginx` as non-root (default in official images)

### Firewall

Origin hosts should allow:

- **Outbound** HTTPS (cloudflared, OS updates, aggregator polls)
- **Inbound SSH** only from admin IPs (or via VPN)
- **No inbound** 80/443 to the public internet

### systemd / process isolation

Run `warpt-power-daemon` under systemd with `User=`, `NoNewPrivileges=yes`, and restricted filesystem access where practical.

---

## Privacy and data minimization

| Do | Don't |
|----|-------|
| Use opaque node IDs in aggregator config and API | Expose real hostnames, rack locations, or IPs |
| Publish fleet aggregates only | Point the public at per-node tunnel URLs |
| Set `POWER_DAEMON_MASK_HOSTNAME=true` | Include facility-identifying info in node IDs |
| Review Chart.js / dashboard labels for internal codenames | Use production internal project names publicly without review |

The per-node API returns power metrics only, but combined with DNS or hostnames it could aid reconnaissance. **Keep nodes allowlisted; publish only through the aggregator.**

---

## Integrity and abuse

### Scraping and resource exhaustion

- nginx `limit_req` on both stacks
- `ALLOWED_IPS` on nodes
- Cloudflare WAF / rate rules on aggregator hostname if abused

### False or stale data

- Monitor aggregator `healthz` and node `reachable` counts
- Alert if fleet total drops sharply (node outage vs attack)
- Aggregator stores append-only `events.jsonl` — protect volume integrity

### Denial of service

- Cloudflare absorbs most L3/L4 attacks on tunneled hostnames
- Tune rate limits to avoid self-DoS from misconfigured pollers
- Keep poll interval ≥ 30–60s unless you have a operational reason and capacity review

---

## Incident response (operator playbook)

### Suspected tunnel token leak

1. Zero Trust → tunnel → **Refresh token**
2. Update `.env` on affected host(s); `docker compose up -d`
3. Review Cloudflare audit logs for new connectors
4. Rotate related API tokens

### Node API exposed without allowlist

1. Set `ALLOWED_IPS` immediately; `docker compose up -d` in daemon-edge
2. Review nginx access logs for unexpected `CF-Connecting-IP` values
3. Consider temporary Cloudflare WAF block rules

### Aggregator compromise

1. Take aggregator stack offline (`docker compose down`)
2. Rotate `TUNNEL_TOKEN`, `AGGREGATOR_API_TOKEN`, and review `nodes.yaml`
3. Restore `data/` from last known-good backup if integrity is uncertain
4. Communicate outage to stakeholders if public dashboard is affected

### DDoS or scraping on public aggregator

1. Tighten Cloudflare WAF / rate limiting on aggregator zone
2. Lower nginx `RATE_LIMIT_RPS` temporarily
3. Enable `AGGREGATOR_API_TOKEN` if only programmatic abuse (dashboard may stay public)

---

## Ongoing operations

| Task | Frequency |
|------|-----------|
| OS and Docker image updates | Monthly (or on CVE) |
| **Push:** rotate / revoke enrollment tokens; review pending nodes | On personnel change or token leak |
| **Pull:** review `ALLOWED_IPS` vs aggregator egress | After any aggregator migration |
| Tunnel token rotation (legacy edge) | Annually or on personnel change |
| Review Cloudflare audit / access logs | Quarterly |
| Test restore from aggregator `data/` backup | Quarterly |
| Re-read this checklist before adding nodes | Each expansion |

---

## Development vs production

| Setting | Development | Production |
|---------|-------------|------------|
| **Push** enrollment tokens | Short TTL in dev OK | Strong random; revoke on leak; optional approval queue |
| **Pull** `ALLOWED_IPS` | Empty OK on isolated network | **Required** |
| `POWER_DAEMON_ADDR` | `127.0.0.1:8088` | `127.0.0.1:8088` |
| `AGGREGATOR_ADMIN_TOKEN` | Set or local-only | **Required** (enforces brute-force lockout & constant-time check) |
| `AGGREGATOR_ADMIN_ALLOWED_IPS` | Empty (allow all) | Recommended (tailnet or management subnet only) |
| `AGGREGATOR_API_TOKEN` | Unset OK | Optional read-only partner token |
| Public HTTPS edge | Optional locally | Aggregator hostname + TLS |
| Cloudflare WAF | Optional | **Enabled** on public zones |

---

## Related docs

- [README.md](README.md) — deployment index (push vs legacy)
- [FLEET-ONBOARDING.md](FLEET-ONBOARDING.md) — push fleet setup
- [ACCESS-CONTROL.md](ACCESS-CONTROL.md) — access model, collaborator tokens, dashboard vs API
- [CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md) — tunnel tokens and ingress (legacy / edge)
- [daemon-edge/README.md](daemon-edge/README.md) — legacy per-node proxy
- [aggregator/README.md](aggregator/README.md) — fleet dashboard and API
