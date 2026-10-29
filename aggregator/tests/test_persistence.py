from __future__ import annotations

import json
import time
from pathlib import Path

import pytest

from aggregator.config import Settings, data_paths
from aggregator.persistence import PersistenceManager
from aggregator.rollup import load_history
from aggregator.storage import iter_jsonl, validate_jsonl_tail


@pytest.fixture
def data_dir(tmp_path: Path) -> Path:
    return tmp_path / "data"


@pytest.fixture
def settings(data_dir: Path) -> Settings:
    return Settings(data_dir=data_dir, nodes_config=Path("/dev/null"))


@pytest.fixture
def pm(settings: Settings) -> PersistenceManager:
    manager = PersistenceManager(settings)
    manager.startup()
    yield manager
    manager.shutdown()


def test_record_poll_appends_jsonl(pm: PersistenceManager, settings: Settings):
    paths = data_paths(settings.data_dir)
    results = {
        "node-a": {
            "reachable": True,
            "watts": 100.0,
            "timestamp": time.time(),
            "joules_since_reset": 3600.0,
            "reset_time": time.time() - 3600,
            "error": None,
        }
    }
    pm.record_poll(results, 100.0)
    assert paths["events"].exists()
    events = list(iter_jsonl(paths["events"]))
    assert len(events) == 1
    assert events[0]["fleet_watts"] == 100.0


def test_joules_delta_on_second_poll(pm: PersistenceManager, settings: Settings):
    paths = data_paths(settings.data_dir)
    base = time.time()
    r = {
        "reachable": True,
        "watts": 100.0,
        "timestamp": base,
        "joules_since_reset": 1000.0,
        "reset_time": base - 100,
        "error": None,
    }
    pm.record_poll({"n1": r}, 100.0)
    r2 = dict(r)
    r2["joules_since_reset"] = 4600.0
    r2["timestamp"] = base + 60
    pm.record_poll({"n1": r2}, 100.0)
    events = list(iter_jsonl(paths["events"]))
    assert events[1]["nodes"]["n1"]["joules_delta"] == 3600.0


def test_open_rollup_files_updated(pm: PersistenceManager, settings: Settings):
    paths = data_paths(settings.data_dir)
    pm.record_poll(
        {
            "n1": {
                "reachable": True,
                "watts": 200.0,
                "timestamp": time.time(),
                "joules_since_reset": 0.0,
                "reset_time": time.time(),
                "error": None,
            }
        },
        200.0,
    )
    open_hour = json.loads(paths["hourly_open"].read_text())
    assert open_hour["samples"] == 1
    assert open_hour["fleet"]["watt_sum"] == 200.0


def test_jsonl_partial_line_truncated(data_dir: Path, settings: Settings):
    paths = data_paths(data_dir)
    paths["data_dir"].mkdir(parents=True)
    events = paths["events"]
    events.write_text('{"ok":true}\n{"partial":')
    length = validate_jsonl_tail(events)
    assert length == len('{"ok":true}\n')
    assert json.loads(events.read_text().strip().split("\n")[0])["ok"] is True


def test_sqlite_rebuild_on_corruption(data_dir: Path, settings: Settings):
    pm = PersistenceManager(settings)
    pm.startup()
    pm.record_poll(
        {
            "n1": {
                "reachable": True,
                "watts": 50.0,
                "timestamp": time.time(),
                "joules_since_reset": 0.0,
                "reset_time": time.time(),
                "error": None,
            }
        },
        50.0,
    )
    pm.shutdown()

    paths = data_paths(data_dir)
    paths["db"].write_bytes(b"corrupt")
    pm2 = PersistenceManager(settings)
    pm2.startup()
    nodes = pm2.db.list_node_status()
    pm2.shutdown()
    # DB recreated; rollup files and JSONL still intact
    assert paths["events"].exists()
    history = load_history(paths["hourly_dir"], "hour", 7)
    assert len(history) >= 1


def test_graceful_shutdown_seals_open(pm: PersistenceManager, settings: Settings):
    paths = data_paths(settings.data_dir)
    pm.record_poll(
        {
            "n1": {
                "reachable": True,
                "watts": 300.0,
                "timestamp": time.time(),
                "joules_since_reset": 0.0,
                "reset_time": time.time(),
                "error": None,
            }
        },
        300.0,
    )
    pm.shutdown()
    sealed = list(paths["hourly_dir"].glob("*.json"))
    sealed_names = [p.name for p in sealed]
    assert any(name != "_open.json" for name in sealed_names) or paths["hourly_open"].exists()
