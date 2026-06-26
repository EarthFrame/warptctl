from __future__ import annotations

from pathlib import Path
from typing import List

import yaml
from pydantic import BaseModel, Field
from pydantic_settings import BaseSettings, SettingsConfigDict


class NodeConfig(BaseModel):
    id: str
    url: str
    name: str | None = None
    description: str | None = None

    @property
    def display_name(self) -> str:
        return self.name or self.id


class NodesFile(BaseModel):
    nodes: List[NodeConfig] = Field(default_factory=list)
    poll_interval_seconds: int = 60


class Settings(BaseSettings):
    model_config = SettingsConfigDict(env_prefix="AGGREGATOR_", env_file=".env", extra="ignore")

    data_dir: Path = Path("/data")
    nodes_config: Path = Path("/config/nodes.yaml")
    poll_interval_seconds: int | None = None
    api_token: str | None = None
    protect_dashboard: bool = False
    org_name: str = "EarthFrame"
    host: str = "0.0.0.0"
    port: int = 8000
    hourly_retention_days: int = 7
    daily_retention_days: int = 365
    snapshot_interval_hours: int = 6


def node_metadata_map(nodes_file: NodesFile) -> dict[str, NodeConfig]:
    return {node.id: node for node in nodes_file.nodes}


def load_nodes(settings: Settings) -> NodesFile:
    path = settings.nodes_config
    if not path.exists():
        return NodesFile()
    with path.open("r", encoding="utf-8") as f:
        raw = yaml.safe_load(f) or {}
    nodes_file = NodesFile.model_validate(raw)
    if settings.poll_interval_seconds is not None:
        nodes_file.poll_interval_seconds = settings.poll_interval_seconds
    return nodes_file


def data_paths(data_dir: Path) -> dict[str, Path]:
    rollups = data_dir / "rollups"
    return {
        "data_dir": data_dir,
        "events": data_dir / "events.jsonl",
        "meta": data_dir / "meta.json",
        "db": data_dir / "aggregator.db",
        "snapshots": data_dir / "snapshots",
        "hourly_dir": rollups / "hourly",
        "daily_dir": rollups / "daily",
        "hourly_open": rollups / "hourly" / "_open.json",
        "daily_open": rollups / "daily" / "_open.json",
    }
