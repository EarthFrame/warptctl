from __future__ import annotations

from pathlib import Path
from typing import List

import yaml
from pydantic import BaseModel, Field, field_validator, model_validator
from pydantic_settings import BaseSettings, SettingsConfigDict

DEFAULT_LOCAL_DAEMON_URL = "http://host.docker.internal:8088"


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
    api_token_file: Path | None = None
    admin_token: str | None = None
    admin_token_file: Path | None = None
    admin_allowed_ips: str | None = None
    database_url: str | None = None
    protect_dashboard: bool = False
    org_name: str = "EarthFrame"
    host: str = "0.0.0.0"
    port: int = 8090
    hourly_retention_days: int = 7
    daily_retention_days: int = 365
    min_push_interval_secs: int = 5
    default_push_interval_secs: int = 60
    default_push_payload: str = "summary"
    require_node_approval: bool = False
    snapshot_interval_hours: int = 6
    local_daemon: bool = False
    local_daemon_url: str = DEFAULT_LOCAL_DAEMON_URL
    local_daemon_id: str = "local"
    local_daemon_name: str | None = "This machine"

    @field_validator("local_daemon", mode="before")
    @classmethod
    def parse_local_daemon_flag(cls, value: object) -> bool:
        if isinstance(value, str):
            return value.strip().lower() in {"1", "true", "yes", "on"}
        return bool(value)

    @model_validator(mode="after")
    def load_token_from_file(self) -> Settings:
        if not self.api_token and self.api_token_file and self.api_token_file.exists():
            self.api_token = self.api_token_file.read_text(encoding="utf-8").strip()
        if not self.admin_token and self.admin_token_file and self.admin_token_file.exists():
            self.admin_token = self.admin_token_file.read_text(encoding="utf-8").strip()
        return self


def apply_local_daemon(nodes_file: NodesFile, settings: Settings) -> NodesFile:
    if not settings.local_daemon:
        return nodes_file
    local = NodeConfig(
        id=settings.local_daemon_id,
        url=settings.local_daemon_url,
        name=settings.local_daemon_name,
    )
    if any(node.id == local.id for node in nodes_file.nodes):
        return nodes_file
    return nodes_file.model_copy(update={"nodes": [local, *nodes_file.nodes]})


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
    return apply_local_daemon(nodes_file, settings)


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
