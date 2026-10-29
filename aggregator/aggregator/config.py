from __future__ import annotations

from pathlib import Path
from typing import List

import yaml
from pydantic import BaseModel, Field, model_validator
from pydantic_settings import BaseSettings, SettingsConfigDict


class NodeConfig(BaseModel):
    id: str
    url: str


class NodesFile(BaseModel):
    nodes: List[NodeConfig] = Field(default_factory=list)
    poll_interval_seconds: int = 60


class Settings(BaseSettings):
    model_config = SettingsConfigDict(env_prefix="AGGREGATOR_", env_file=".env", extra="ignore")

    data_dir: Path = Path("/data")
    nodes_config: Path = Path("/config/nodes.yaml")
    poll_interval_seconds: int | None = None
    api_token: str | None = None
    api_token_file: Path | None = None
    database_url: str | None = None
    protect_dashboard: bool = False
    host: str = "0.0.0.0"
    port: int = 8000
    hourly_retention_days: int = 7
    daily_retention_days: int = 365
    min_push_interval_secs: int = 5
    default_push_interval_secs: int = 60
    default_push_payload: str = "summary"
    require_node_approval: bool = False
    snapshot_interval_hours: int = 6

    @model_validator(mode="after")
    def load_token_from_file(self) -> Settings:
        if not self.api_token and self.api_token_file and self.api_token_file.exists():
            self.api_token = self.api_token_file.read_text(encoding="utf-8").strip()
        return self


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
