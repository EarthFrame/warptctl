#!/usr/bin/env bash
# Start daemon-edge on the tailnet (default). Pass -f docker-compose.cloudflare.yml for a public URL.
set -euo pipefail
cd "$(dirname "$0")"
exec docker compose -f docker-compose.yml "$@"
