#!/usr/bin/env bash
# Start daemon-edge on the tailnet (host network — real client IPs for ALLOWED_IPS).
# Public URL: docker compose -f docker-compose.yml -f docker-compose.cloudflare.yml up -d
set -euo pipefail
cd "$(dirname "$0")"
exec docker compose -f docker-compose.yml -f docker-compose.host.yml "$@"
