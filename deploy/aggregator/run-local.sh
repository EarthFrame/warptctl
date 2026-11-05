#!/usr/bin/env bash
# Run the fleet aggregator natively on the host (no Docker).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
APP="$ROOT/app"
DATA="${AGGREGATOR_DATA_DIR:-$ROOT/data}"
CONFIG="${AGGREGATOR_NODES_CONFIG:-$ROOT/config/nodes.yaml}"

mkdir -p "$DATA"
if [[ ! -f "$CONFIG" ]]; then
  cp "$ROOT/config/nodes.yaml.example" "$CONFIG" 2>/dev/null || : >"$CONFIG"
fi

export AGGREGATOR_DATA_DIR="$DATA"
export AGGREGATOR_NODES_CONFIG="$CONFIG"

cd "$APP"
if ! python3 -c "import aggregator" 2>/dev/null; then
  pip install -e ".[dev]"
fi

echo "Aggregator data: $DATA"
echo "Listening on ${AGGREGATOR_HOST:-0.0.0.0}:${AGGREGATOR_PORT:-8090}"
echo "Dashboard: http://127.0.0.1:${AGGREGATOR_PORT:-8090}/"
exec python3 -m aggregator
