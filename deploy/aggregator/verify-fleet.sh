#!/usr/bin/env bash
# Check that each configured node (and optional local daemon) is reachable.
set -euo pipefail
cd "$(dirname "$0")"

CONFIG="${AGGREGATOR_NODES_CONFIG:-config/nodes.yaml}"
if [[ ! -f "${CONFIG}" ]]; then
  echo "Missing ${CONFIG} — run ./setup.sh first" >&2
  exit 1
fi

# shellcheck disable=SC1091
[[ -f .env ]] && set -a && source .env && set +a

python3 - "${CONFIG}" <<'PY'
import os
import sys
import urllib.error
import urllib.request
from pathlib import Path


def parse_bool(value: str | None) -> bool:
    return (value or "").strip().lower() in {"1", "true", "yes", "on"}


def parse_nodes(path: Path) -> list[dict[str, str]]:
    nodes: list[dict[str, str]] = []
    current: dict[str, str] = {}
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("- id:"):
            if current.get("id") and current.get("url"):
                nodes.append(current)
            current = {"id": line.split(":", 1)[1].strip()}
        elif line.startswith("name:"):
            current["name"] = line.split(":", 1)[1].strip()
        elif line.startswith("url:"):
            current["url"] = line.split(":", 1)[1].strip()
    if current.get("id") and current.get("url"):
        nodes.append(current)
    return nodes


path = Path(sys.argv[1])
nodes = parse_nodes(path)

if parse_bool(os.environ.get("AGGREGATOR_LOCAL_DAEMON")):
    local_id = os.environ.get("AGGREGATOR_LOCAL_DAEMON_ID", "local")
    if not any(node["id"] == local_id for node in nodes):
        nodes.insert(
            0,
            {
                "id": local_id,
                "name": os.environ.get("AGGREGATOR_LOCAL_DAEMON_NAME", "This machine"),
                "url": os.environ.get(
                    "AGGREGATOR_LOCAL_DAEMON_URL", "http://host.docker.internal:8088"
                ),
            },
        )

if not nodes:
    print("Nothing to verify — add nodes to config/nodes.yaml or set AGGREGATOR_LOCAL_DAEMON=true")
    sys.exit(0)

ok = 0
fail = 0
for node in nodes:
    node_id = node["id"]
    name = node.get("name") or node_id
    base = node["url"].rstrip("/")
    url = f"{base}/public/v1/warpt/healthz"
    try:
        with urllib.request.urlopen(url, timeout=10) as resp:
            resp.read(200)
        print(f"OK   {name} ({node_id}) — {url}")
        ok += 1
    except urllib.error.HTTPError as e:
        hint = ""
        if e.code == 403:
            hint = " — check ALLOWED_IPS on the node includes the aggregator's Tailscale IP"
        print(f"FAIL {name} ({node_id}) — HTTP {e.code}{hint}")
        fail += 1
    except Exception as e:
        print(f"FAIL {name} ({node_id}) — {e}")
        fail += 1

print()
print(f"{ok} reachable, {fail} failed")
sys.exit(1 if fail else 0)
PY
