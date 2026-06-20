#!/usr/bin/env bash
# Check that each node in config/nodes.yaml is reachable from this host.
set -euo pipefail
cd "$(dirname "$0")"

CONFIG="${AGGREGATOR_NODES_CONFIG:-config/nodes.yaml}"
if [[ ! -f "${CONFIG}" ]]; then
  echo "Missing ${CONFIG} — run ./setup.sh first" >&2
  exit 1
fi

python3 - "${CONFIG}" <<'PY'
import sys
import urllib.error
import urllib.request
from pathlib import Path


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
if not nodes:
    print("No nodes in config — edit config/nodes.yaml")
    sys.exit(1)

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
            hint = " — check ALLOWED_IPS on the node includes this host's egress IP"
        print(f"FAIL {name} ({node_id}) — HTTP {e.code}{hint}")
        fail += 1
    except Exception as e:
        print(f"FAIL {name} ({node_id}) — {e}")
        fail += 1

print()
print(f"{ok} reachable, {fail} failed")
sys.exit(1 if fail else 0)
PY
