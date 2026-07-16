# Deploy

**[QUICKSTART.md](QUICKSTART.md)** — start here. Phased setup: public dashboard first, add tailnet nodes later.

| Directory | Role |
|-----------|------|
| [aggregator/](aggregator/) | Public dashboard + API; polls fleet URLs |
| [daemon-edge/](daemon-edge/) | Per-node nginx proxy in front of `warpt-power-daemon` |

| Doc | When to read |
|-----|----------------|
| [QUICKSTART.md](QUICKSTART.md) | First deployment |
| [CLOUDFLARE-TUNNEL.md](CLOUDFLARE-TUNNEL.md) | Tunnel token / hostname |
| [SECURITY.md](SECURITY.md) | Before going public |
| [ACCESS-CONTROL.md](ACCESS-CONTROL.md) | IP allowlists and API tokens |

**Defaults:** nodes on the **Tailscale tailnet**; `nodes.yaml` accepts **any reachable URL** (tailnet, `https://` tunnel, localhost).
