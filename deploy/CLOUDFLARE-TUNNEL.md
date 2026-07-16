# Cloudflare Tunnel setup

**Start with [QUICKSTART.md](QUICKSTART.md).** You typically need **one** tunnel for the public aggregator dashboard. Measurement nodes stay on the Tailscale tailnet by default — use Cloudflare on a node only when `nodes.yaml` lists an `https://` URL for it.

Both [`aggregator`](aggregator/) (required for public dashboard) and optionally [`daemon-edge`](daemon-edge/) (`docker-compose.cloudflare.yml`) run `cloudflared` in Docker with a **`TUNNEL_TOKEN`** environment variable. This is a **remotely-managed** tunnel: routing (public hostnames → origin URL) is stored in Cloudflare, not in a local `config.yml`.

You need:

- A domain on Cloudflare (DNS managed by Cloudflare)
- A [Cloudflare Zero Trust](https://one.dash.cloudflare.com/) account (free tier is fine)

---

## Which approach to use?

| Method | Best for |
|--------|----------|
| **Dashboard** | First-time setup; configuring public hostnames visually |
| **`cloudflared` CLI** | Retrieving a token for an existing tunnel; scripting DNS |
| **Cloudflare API** | Fully automated / infrastructure-as-code |

Our Docker Compose files expect the **run token** (`eyJh…`), not a locally-managed credentials JSON file.

---

## Option A — Dashboard (recommended)

### 1. Create the tunnel

1. Open **[Cloudflare Zero Trust](https://one.dash.cloudflare.com/)**.
2. Go to **Networks** → **Connectors** → **Cloudflare Tunnels**
   (older UI: **Access** → **Networks** → **Tunnels**).
3. Click **Create a tunnel**.
4. Choose **Cloudflared** as the connector type.
5. Enter a name (e.g. `node1-power` or `fleet-aggregator`).
6. Click **Save tunnel**.

### 2. Copy the token

On the **Install connector** step, Cloudflare shows a command like:

```sh
cloudflared tunnel --no-autoupdate run --token eyJhIjoi...
```

Copy only the `eyJhIjoi...` part into `.env`:

```sh
TUNNEL_TOKEN=eyJhIjoi...
```

You do **not** need to run that command on the host — Docker Compose runs `cloudflared` for you.

### 3. Add a public hostname (ingress)

Still in the tunnel setup wizard (or later: **Edit tunnel** → **Public Hostname**):

| Field | daemon-edge (optional public node) | aggregator (required) |
|-------|-------------------------------------|------------------------|
| **Subdomain** | e.g. `node1` | e.g. `power` |
| **Domain** | your zone, e.g. `example.com` | same |
| **Service type** | HTTP | HTTP |
| **URL** | `http://nginx:80` | `http://nginx:80` |

For tailnet-only nodes, skip daemon-edge tunnel setup — use `http://node-01.your-tailnet.ts.net` in `nodes.yaml` instead.

Use `http://nginx:80` — not `localhost`. Inside Docker Compose, `cloudflared` and `nginx` share the same network and `nginx` is the service name.

4. Click **Save**. DNS is created automatically if the domain is on Cloudflare.

### 4. Retrieve the token later

If you lose the token:

1. **Zero Trust** → **Networks** → **Connectors** → **Cloudflare Tunnels**.
2. Click the tunnel name → **Configure**.
3. Open the **Install connector** / **Overview** tab.
4. Copy the token from the install command (`eyJh…`).

To rotate: same page → **Refresh token** → update `.env` on the server → `docker compose up -d`.

---

## Option B — `cloudflared` CLI

Install `cloudflared` on your laptop or ops machine (not required on the measurement host):

```sh
# Linux (amd64) — see https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/
curl -L https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64 -o cloudflared
chmod +x cloudflared
sudo mv cloudflared /usr/local/bin/
```

macOS: `brew install cloudflared`

### Log in (one time)

```sh
cloudflared tunnel login
```

Opens a browser to authorize against your Cloudflare account.

### List tunnels and get a token

For a **remotely-managed** tunnel already created in the dashboard or API:

```sh
cloudflared tunnel list
cloudflared tunnel token <TUNNEL-UUID>
```

The second command prints the `eyJh…` run token. Put it in `TUNNEL_TOKEN`.

### Route DNS via CLI (optional)

If you created the tunnel in the dashboard but want to add DNS from the terminal:

```sh
cloudflared tunnel route dns <TUNNEL-UUID-or-name> node1.example.com
```

Public hostname **service URL** (`http://nginx:80`) must still be set in the Zero Trust dashboard (or via API below) — the CLI `route dns` command only creates the DNS record.

### Locally-managed tunnels (not our default)

```sh
cloudflared tunnel create my-tunnel   # writes ~/.cloudflared/<uuid>.json
```

This creates a **locally-managed** tunnel using a credentials file, not a run token. Our Compose stacks are wired for `TUNNEL_TOKEN` instead. To use locally-managed tunnels you would mount `config.yml` + credentials into the `cloudflared` container — that is not the default in this repo.

---

## Option C — Cloudflare API

Useful for automation. You need a [Cloudflare API token](https://dash.cloudflare.com/profile/api-tokens) with:

| Type | Item | Permission |
|------|------|------------|
| Account | Cloudflare Tunnel | Edit |
| Zone | DNS | Edit |

Set variables:

```sh
export CLOUDFLARE_API_TOKEN="your-api-token"
export ACCOUNT_ID="your-account-id"   # dash.cloudflare.com → any zone → Overview → Account ID
```

### Create tunnel (returns token immediately)

```sh
curl -s "https://api.cloudflare.com/client/v4/accounts/$ACCOUNT_ID/cfd_tunnel" \
  --request POST \
  --header "Authorization: Bearer $CLOUDFLARE_API_TOKEN" \
  --header "Content-Type: application/json" \
  --data '{"name":"node1-power","config_src":"cloudflare"}' | jq .
```

Save:

- `.result.id` — tunnel UUID
- `.result.token` — value for `TUNNEL_TOKEN`

`config_src: "cloudflare"` means remotely-managed (matches our Docker setup).

### Add public hostname (ingress)

```sh
export TUNNEL_ID="paste-tunnel-uuid"
export ZONE_ID="your-zone-id"

curl -s "https://api.cloudflare.com/client/v4/accounts/$ACCOUNT_ID/cfd_tunnel/$TUNNEL_ID/configurations" \
  --request PUT \
  --header "Authorization: Bearer $CLOUDFLARE_API_TOKEN" \
  --header "Content-Type: application/json" \
  --data '{
    "config": {
      "ingress": [
        {
          "hostname": "node1.example.com",
          "service": "http://nginx:80"
        },
        {
          "service": "http_status:404"
        }
      ]
    }
  }'
```

The final `http_status:404` catch-all rule is required.

### Get token for an existing tunnel

```sh
curl -s "https://api.cloudflare.com/client/v4/accounts/$ACCOUNT_ID/cfd_tunnel/$TUNNEL_ID/token" \
  --request GET \
  --header "Authorization: Bearer $CLOUDFLARE_API_TOKEN" | jq -r .result
```

---

## One tunnel per host vs one tunnel for many hostnames

**Per measurement node (daemon-edge):** one tunnel per machine is simplest — each gets its own token and hostname (`node1.example.com`, `node2.example.com`, …).

**Aggregator:** one tunnel with one hostname (e.g. `power.example.com`).

You can also use **one tunnel** with **multiple public hostnames** (different subdomains, same token) if you prefer fewer connectors. Each hostname still needs its own ingress rule pointing at the correct origin; separate stacks on separate hosts each run their own `cloudflared` with the same or different tokens depending on design.

---

## Wire up `.env` and start

**daemon-edge** (`deploy/daemon-edge/.env`):

```sh
TUNNEL_TOKEN=eyJhIjoi...
NODE_PUBLIC_HOSTNAME=node1.example.com
ALLOWED_IPS=203.0.113.10   # aggregator egress IP; empty = dev only
```

**aggregator** (`deploy/aggregator/.env`):

```sh
TUNNEL_TOKEN=eyJhIjoi...
AGGREGATOR_PUBLIC_HOSTNAME=power.example.com
```

Then:

```sh
docker compose up -d
```

Verify:

```sh
curl -s https://node1.example.com/public/v1/warpt/healthz
curl -s https://power.example.com/api/v1/healthz
```

---

## Security notes

Tunnel tokens grant connector access — see **[Public deployment security](SECURITY.md)** for secrets handling, WAF, token rotation, and incident response. Do not duplicate tokens in chat, tickets, or git.

---

## References

- [Set up Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/get-started/)
- [Create a tunnel (API)](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/get-started/create-remote-tunnel-api/)
- [Get the tunnel token](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/configure-tunnels/remote-tunnel-permissions/)
- [cloudflared downloads](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/)
