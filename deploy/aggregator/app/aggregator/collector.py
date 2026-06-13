from __future__ import annotations

import asyncio
import logging
import time
from typing import Any

import httpx

from aggregator.config import NodeConfig

logger = logging.getLogger(__name__)

METRICS_PATH = "/public/v1/warpt/power/metrics"
TIMEOUT = 10.0


async def fetch_node(client: httpx.AsyncClient, node: NodeConfig) -> dict[str, Any]:
    url = node.url.rstrip("/") + METRICS_PATH
    try:
        response = await client.get(url, timeout=TIMEOUT)
        response.raise_for_status()
        data = response.json()
        total = data.get("total", {})
        return {
            "reachable": True,
            "watts": float(total.get("watts", 0.0)),
            "timestamp": float(data.get("timestamp", time.time())),
            "joules_since_reset": float(total.get("joules_since_reset", 0.0)),
            "reset_time": float(data.get("reset_time", 0.0)),
            "error": None,
        }
    except Exception as e:
        logger.warning("poll failed for %s: %s", node.id, e)
        return {
            "reachable": False,
            "watts": None,
            "timestamp": time.time(),
            "joules_since_reset": None,
            "reset_time": None,
            "error": str(e),
        }


async def poll_all_nodes(nodes: list[NodeConfig]) -> dict[str, dict[str, Any]]:
    async with httpx.AsyncClient(follow_redirects=True) as client:
        tasks = [fetch_node(client, node) for node in nodes]
        results = await asyncio.gather(*tasks)
    return {node.id: result for node, result in zip(nodes, results)}


def fleet_watts(node_results: dict[str, dict[str, Any]]) -> float:
    return sum(
        r["watts"]
        for r in node_results.values()
        if r.get("reachable") and r.get("watts") is not None
    )
