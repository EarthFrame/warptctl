# Access control

Who can reach what in the warpt-daemon deployment stack, how to give collaborators API access, and how to operate tokens securely.

For the production security checklist, see **[SECURITY.md](SECURITY.md)**. This document is the access-model deep dive.

**Push-first fleets:** compute nodes are not reachable from the internet; the aggregator accepts **`POST /api/v1/ingest`** with per-node Bearer secrets after join. See **[FLEET-ONBOARDING.md](FLEET-ONBOARDING.md)**. The diagram below describes the **legacy pull** path where the collector polls node APIs through daemon-edge.

---

## Overview

The fleet has three distinct audiences:

1. **The public** — views the aggregator dashboard (fleet totals, charts).
2. **Collaborators** — use the aggregator HTTP API programmatically (scripts, integrations, tray fleet mode).
3. **Fleet data plane** — **push:** nodes POST to `/api/v1/ingest` with node secrets; **legacy pull:** aggregator polls per-node APIs (daemon-edge only).

Individual node daemons are **not** for public or collaborator access. On legacy pull deployments they are locked to aggregator egress IPs via `ALLOWED_IPS`.

```mermaid
flowchart TB
    subgraph public [Public internet]
        Browser[Browser visitors]
        Friend[Collaborator scripts]
    end

    subgraph cf [Cloudflare edge]
        WAF[WAF + TLS]
    end

    subgraph agg [Aggregator host]
        NginxAgg[nginx rate limit]
        Dashboard["GET / dashboard"]
        PartnerAPI["GET /api/v1/*"]
        Collector[Collector loop]
    end

    subgraph nodes [Per-node daemon-edge]
        NginxNode[nginx IP allowlist]
        Daemon[warpt-power-daemon]
    end

    Browser --> WAF --> NginxAgg --> Dashboard
    Friend --> WAF --> NginxAgg --> PartnerAPI
    Collector --> NginxNode --> Daemon
```

### Surface summary

| Surface | Intended audience | Mechanism today | Notes |
|---------|-------------------|-----------------|-------|
| Node `/public/v1/warpt/*` | Legacy pull only | `ALLOWED_IPS` in [daemon-edge](daemon-edge/) | Not used on push-first nodes (loopback only) |
| `POST /api/v1/fleet/join` | New nodes | `enrollment_token` in body | Issued via admin API |
| `POST /api/v1/ingest` | Registered nodes | Bearer `node_secret` | Push metrics |
| Dashboard `/` + `/static` | Public | No auth (optional protect) | EarthFrame-branded UI |
| Aggregator API `/api/v1/*` | Collaborators / admin | Optional `AGGREGATOR_API_TOKEN` | Admin PATCH for fleet/node policy |
| Cloudflare `TUNNEL_TOKEN` | Operators only | `.env` on edge hosts | Legacy / public HTTPS edge |

---

## Node lockdown (daemon-edge, legacy pull)

Per-node APIs exist so the aggregator can poll them. They must not be scraped by the public or by collaborators.

### How it works today

[daemon-edge nginx](daemon-edge/nginx/templates/default.conf.template) enforces:

- **IP allowlist** — `ALLOWED_IPS` in `.env` (comma-separated IPs or CIDRs). Client IP comes from `CF-Connecting-IP` on tunnel traffic.
- **Rate limiting** — `RATE_LIMIT_RPS` / `RATE_LIMIT_BURST` per client IP.
- **Path filter** — only `/public/v1/warpt/*` is proxied; everything else returns 404.

**Empty `ALLOWED_IPS` means allow all.** That is for local development only. In production, an empty allowlist is a severity-1 misconfiguration.

### Multiple aggregator hosts

If you run more than one aggregator (separate hosts, separate egress IPs), list every aggregator egress IP on every node:

```sh
# deploy/daemon-edge/.env
ALLOWED_IPS=203.0.113.50,203.0.113.51
```

Each aggregator polls nodes independently. Aggregators do not share collaborator API tokens.

Optional: add break-glass ops IPs for manual `curl` debugging:

```sh
ALLOWED_IPS=203.0.113.50,198.51.100.0/24
```

### What collaborators must never receive

- Per-node tunnel hostnames or URLs (keep these in `nodes.yaml` on the aggregator only)
- `TUNNEL_TOKEN` for any node tunnel
- Write access to `ALLOWED_IPS` or daemon-edge `.env` files

The aggregator needs **no secrets** to poll nodes when `ALLOWED_IPS` is correct. Do not embed API keys in `nodes.yaml` URLs — they end up in logs and config backups.

---

## Public dashboard vs protected API

### What the public sees

The aggregator dashboard at `GET /` is intentionally public. It shows:

- Fleet total watts and historical charts
- Opaque node IDs (`rack-a-01`) and up/down status

It does **not** expose real hostnames, internal IPs, or per-node tunnel URLs.

### Current behavior (important)

The dashboard loads data by calling `/api/v1/*` from the browser **without** a Bearer token ([dashboard.html](aggregator/app/aggregator/templates/dashboard.html)).

When `AGGREGATOR_API_TOKEN` is set in [auth.py](aggregator/app/aggregator/auth.py):

- All `/api/v1/*` routes require `Authorization: Bearer <token>`.
- The public dashboard **breaks** (401 on every chart/metric fetch).
- Setting `AGGREGATOR_PROTECT_DASHBOARD=true` also locks `GET /` — the entire site requires a token.

**Today you must choose one of:**

| Configuration | Dashboard | API | Use when |
|---------------|-----------|-----|----------|
| No `AGGREGATOR_API_TOKEN` | Public | Public | Transparency-first; rely on WAF + rate limits for abuse |
| Token set, `AGGREGATOR_PROTECT_DASHBOARD=false` | Broken | Token required | Do not use in production |
| Token set, `AGGREGATOR_PROTECT_DASHBOARD=true` | Token required | Token required | Private dashboard + API (not public transparency) |

Until the target design below is implemented, a **public dashboard with a token-gated partner API** requires leaving `AGGREGATOR_API_TOKEN` unset and accepting a public API, or locking everything behind a single shared token.

### Target design (not yet implemented)

The recommended fix is a route split:

| Path prefix | Auth | Consumer |
|-------------|------|----------|
| `/api/v1/public/*` | None | Dashboard browser fetches only |
| `/api/v1/*` | Bearer required | Collaborator scripts and integrations |

Same JSON responses on both prefixes. Multi-token support (see below) applies only to `/api/v1/*`.

See [Appendix: future implementation](#appendix-future-implementation-not-yet-built) for the planned code changes.

---

## Collaborator token management

### What works today

A single shared secret via `AGGREGATOR_API_TOKEN`:

```sh
# Generate
openssl rand -base64 32

# deploy/aggregator/.env
AGGREGATOR_API_TOKEN=your-long-random-token
AGGREGATOR_PROTECT_DASHBOARD=false
```

Restart after changes:

```sh
cd deploy/aggregator
docker compose up -d
```

**Usage** (when token is set and dashboard is not the goal):

```http
GET https://power.example.com/api/v1/aggregate/now
Authorization: Bearer your-long-random-token
```

Example:

```sh
curl -s -H "Authorization: Bearer $TOKEN" \
  https://power.example.com/api/v1/aggregate/now | jq .
```

| Operation | How (today) |
|-----------|-------------|
| **Issue** | Generate token, set in `.env`, restart, email token to collaborator |
| **Rotate** | Generate new token, update `.env`, restart, email new token to all holders |
| **Revoke one person** | Not possible — one shared secret revokes everyone on rotate |

### Manual token registry (recommended now)

Keep a registry **outside git** — password manager vault, encrypted spreadsheet, or ops wiki:

| Field | Example |
|-------|---------|
| id | `bob-scripts` |
| owner | `bob@example.com` |
| created | `2026-06-15` |
| status | `active` / `revoked` |
| last_rotated | `2026-06-15` |
| notes | "Monitoring cron on homelab" |

Rules:

- Show the plaintext token to the collaborator **once** at issuance (secure email, 1Password share, Signal, etc.).
- On the server, store only the value in `.env` — not in git.
- Never put tokens in query strings, tickets, or chat logs you cannot delete.
- `chmod 600` on `.env` and any registry file on disk.

### Target workflow (when code is implemented)

Planned operator workflow:

```sh
docker compose exec aggregator python -m aggregator.cli_tokens issue --name "friend-bob"
# Print token once → email to collaborator
```

Planned on-disk registry at `config/api_tokens.yaml` (hashes only):

```yaml
tokens:
  - id: bob-scripts
    name: "Bob monitoring scripts"
    hash: "sha256:..."       # hex digest; never store plaintext
    status: active             # active | rotating | revoked
    created: "2026-06-15"
    # expires: "2027-06-15"    # optional
```

| Command | Action |
|---------|--------|
| `issue --name "..."` | Generate token, append hash, print plaintext once |
| `list` | Show metadata; never print secrets |
| `revoke --id ...` | Set `status: revoked` |
| `rotate --id ...` | Mark old `rotating`, issue new, grace period with both valid |

Rotation without downtime: two tokens valid briefly (`rotating` + new `active`), then revoke the old one.

---

## Security rules

- **HTTPS only** — Cloudflare terminates TLS; never send tokens over plain HTTP.
- **Never log `Authorization` headers** — in nginx, app, or Cloudflare log pipelines.
- **File permissions** — `chmod 600` on `.env` and token registry files.
- **No tokens in URLs** — use the `Authorization: Bearer` header only.
- **Dashboard data is public by design** — API tokens control programmatic access and reduce scraping abuse. They do not hide data from someone who can load the dashboard page (once the public/partner route split exists, the dashboard will use unauthenticated public routes).
- **Separate secret classes** — do not reuse `TUNNEL_TOKEN`, `AGGREGATOR_API_TOKEN`, or SSH keys for collaborator API access.

---

## Optional hardening

These are **additional** layers. None replace Bearer tokens if the partner API stays on a public Cloudflare hostname.

### Tailscale / Netbird

You can expose the partner API on a private mesh instead of (or in addition to) public HTTPS:

- Public hostname → dashboard only (block `/api/v1/*` at nginx).
- `tailscale serve` or a mesh-only hostname → API for mesh members.

Trade-offs:

- Collaborators must join your mesh — no simple "email a token" workflow unless you also use Bearer auth on the private endpoint.
- Good for admin or high-trust integrations; optional extra layer on top of Bearer tokens.

### Cloudflare WAF

Enable on the aggregator hostname regardless. Tune rate rules if you see scraping on public endpoints.

---

## Incident response

### Collaborator API token leaked

1. Generate a new token; update `AGGREGATOR_API_TOKEN` in `.env`.
2. `docker compose up -d` in `deploy/aggregator`.
3. Email new token to legitimate holders; tell them the old token is dead.
4. Review access logs for unusual `/api/v1/*` traffic before rotation.

When multi-token support exists: `revoke --id <leaked-id>` or `rotate --id <leaked-id>` instead of rotating everyone.

### Node API exposed without allowlist

1. Set `ALLOWED_IPS` on every node's `deploy/daemon-edge/.env` immediately.
2. `docker compose up -d` in each daemon-edge stack.
3. Review nginx logs for unexpected `CF-Connecting-IP` values.
4. Consider temporary Cloudflare WAF blocks.

### Cloudflare tunnel token leaked

1. Zero Trust → tunnel → **Refresh token**.
2. Update `TUNNEL_TOKEN` in affected `.env`; `docker compose up -d`.
3. Review Cloudflare audit logs for new connectors.

See **[SECURITY.md](SECURITY.md)** for the full incident playbook.

---

## Appendix: future implementation (not yet built)

The following code changes are planned but **not implemented**. This section serves as a spec for when you want public dashboard + token-gated partner API with per-collaborator tokens.

### 1. Public vs partner routes

- Extract shared handlers in [routes.py](aggregator/app/aggregator/api/routes.py).
- `public_router` → `/api/v1/public`, no auth.
- `partner_router` → `/api/v1`, Bearer required when tokens configured.
- Update [dashboard.html](aggregator/app/aggregator/templates/dashboard.html) to fetch `/api/v1/public/*`.

### 2. Multi-token registry

- `aggregator/tokens.py` — load YAML, verify SHA-256 with `secrets.compare_digest`.
- `AGGREGATOR_API_TOKENS_FILE` in settings; mount `config/api_tokens.yaml` in docker-compose.
- Keep `AGGREGATOR_API_TOKEN` as deprecated fallback for single-token migration.

### 3. Token CLI

- `python -m aggregator.cli_tokens` — `issue`, `list`, `revoke`, `rotate`.
- Token format: `warpt_<id>_<secret>` for ops traceability.

### 4. Tests

- Public routes work without auth when tokens exist.
- Partner routes return 401 without Bearer; 200 with valid token.
- Revoked and expired tokens rejected.

### 5. Documentation

- Update this doc to move "target" sections to "current" once shipped.

---

## Related docs

- [SECURITY.md](SECURITY.md) — production checklist
- [aggregator/README.md](aggregator/README.md) — fleet dashboard and API
- [daemon-edge/README.md](daemon-edge/README.md) — per-node proxy
- [CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md) — tunnel tokens and ingress
