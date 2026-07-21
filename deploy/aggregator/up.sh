#!/usr/bin/env bash
# Start the public aggregator stack (Cloudflare tunnel + tailnet polling).
set -euo pipefail
cd "$(dirname "$0")"

compose=(docker compose -f docker-compose.yml -f docker-compose.tailnet.yml)
if [[ -f .env ]] && grep -Eq '^AGGREGATOR_LOCAL_DAEMON=(1|true|yes|on)' .env; then
  compose+=(-f docker-compose.local.yml)
fi

exec "${compose[@]}" "$@"
