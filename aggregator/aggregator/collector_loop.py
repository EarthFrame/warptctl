from __future__ import annotations

import asyncio
import logging
from typing import TYPE_CHECKING

from aggregator.collector import fleet_watts, poll_all_nodes
from aggregator.config import NodesFile

if TYPE_CHECKING:
    from aggregator.persistence import PersistenceManager

logger = logging.getLogger(__name__)


class CollectorLoop:
    def __init__(self, nodes: NodesFile, persistence: PersistenceManager):
        self.nodes = nodes
        self.persistence = persistence
        self._task: asyncio.Task | None = None
        self._stop = asyncio.Event()

    async def start(self) -> None:
        self._stop.clear()
        self._task = asyncio.create_task(self._run(), name="collector")

    async def stop(self) -> None:
        self._stop.set()
        if self._task:
            await self._task
            self._task = None

    async def _run(self) -> None:
        interval = self.nodes.poll_interval_seconds
        while not self._stop.is_set():
            start_time = asyncio.get_event_loop().time()
            try:
                await self._poll_once()
            except Exception:
                logger.exception("poll cycle failed")
            
            elapsed = asyncio.get_event_loop().time() - start_time
            sleep_time = max(0.1, interval - elapsed)
            
            try:
                await asyncio.wait_for(self._stop.wait(), timeout=sleep_time)
            except asyncio.TimeoutError:
                pass

    async def _poll_once(self) -> None:
        pull_nodes = self.nodes.nodes
        results: dict[str, dict[str, Any]] = {}
        if pull_nodes:
            results = await poll_all_nodes(pull_nodes)
        elif not self.persistence.db.list_fleet_nodes():
            logger.debug("no pull nodes and no push nodes registered")
            return
        total = fleet_watts(results) if results else self._fleet_watts_from_db()
        if results:
            self.persistence.record_poll(results, total)

    def _fleet_watts_from_db(self) -> float:
        nodes = self.persistence.db.list_node_status()
        return sum(n["watts"] or 0 for n in nodes if n["reachable"])
