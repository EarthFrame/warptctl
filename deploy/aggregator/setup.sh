#!/usr/bin/env bash
# Prepare aggregator config.
set -euo pipefail
cd "$(dirname "$0")"

created=0

if [[ ! -f .env ]]; then
  cp .env.example .env
  echo "Created .env"
  created=1
fi

if [[ ! -f config/nodes.yaml ]]; then
  cp config/nodes.yaml.example config/nodes.yaml
  echo "Created config/nodes.yaml"
  created=1
fi

chmod +x up.sh 2>/dev/null || true

echo ""
echo "=== Power aggregator setup ==="
echo ""
echo "Full walkthrough: ../QUICKSTART.md"
echo ""
echo "1. Edit .env"
echo "   TUNNEL_TOKEN=...              (see ../CLOUDFLARE-TUNNEL.md)"
echo "   AGGREGATOR_LOCAL_DAEMON=true  (optional — poll daemon on this host)"
echo ""
echo "2. Edit config/nodes.yaml when you have remote nodes"
echo "   url: http://node-01.your-tailnet.ts.net  (or any reachable base URL)"
echo ""
echo "3. On each measurement node (deploy/daemon-edge/.env):"
if command -v tailscale >/dev/null 2>&1; then
  ts_ip="$(tailscale ip -4 2>/dev/null || true)"
  if [[ -n "${ts_ip}" ]]; then
    echo "   ALLOWED_IPS=${ts_ip}   # this host — use aggregator host's IP on other nodes"
  else
    echo "   ALLOWED_IPS=<aggregator host tailscale ip -4>"
  fi
else
  echo "   ALLOWED_IPS=<aggregator host tailscale ip -4>"
fi
echo ""
echo "4. Start:"
echo "   ./up.sh up -d --build"
echo ""
echo "5. After adding nodes:"
echo "   ./verify-fleet.sh"
echo ""

if [[ "${created}" -eq 1 ]]; then
  echo "Config files created — edit .env before starting."
else
  echo "Config files already exist."
fi
