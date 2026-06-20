#!/usr/bin/env bash
# Prepare aggregator config for a small fleet (5–7 machines).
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

echo ""
echo "=== Fleet aggregator setup ==="
echo ""
echo "1. Edit config/nodes.yaml"
echo "   Add each machine: id, name, description, url (tunnel hostname)"
echo ""
echo "2. Edit .env"
echo "   Set TUNNEL_TOKEN (see ../CLOUDFLARE-TUNNEL.md)"
echo "   Optional: AGGREGATOR_API_TOKEN=\$(openssl rand -base64 32)"
echo ""
echo "3. On every measurement node (deploy/daemon-edge/.env):"
if command -v curl >/dev/null 2>&1; then
  egress="$(curl -fsSL --max-time 5 https://ifconfig.me 2>/dev/null || true)"
  if [[ -n "${egress}" ]]; then
    echo "   ALLOWED_IPS=${egress}"
  else
    echo "   ALLOWED_IPS=<this host's public egress IP>"
  fi
else
  echo "   ALLOWED_IPS=<this host's public egress IP>"
fi
echo "   (Only the aggregator may poll nodes — see ../SECURITY.md)"
echo ""
echo "4. Start the stack:"
echo "   docker compose up -d --build"
echo ""
echo "5. Verify connectivity:"
echo "   ./verify-fleet.sh"
echo ""

if [[ "${created}" -eq 1 ]]; then
  echo "Config files created — edit them before starting."
else
  echo "Config files already exist."
fi
