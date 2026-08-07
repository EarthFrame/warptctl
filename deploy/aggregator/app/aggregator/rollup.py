from __future__ import annotations

import json
import shutil
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

from aggregator.storage import (
    JOULES_PER_KWH,
    atomic_write_json,
    bucket_iso_day,
    bucket_iso_hour,
    bucket_key_day,
    bucket_key_hour,
    read_json_file,
    utc_now_iso,
)


def empty_open_bucket(bucket: str, granularity: str) -> dict[str, Any]:
    return {
        "bucket": bucket,
        "granularity": granularity,
        "started_at": utc_now_iso(),
        "samples": 0,
        "fleet": {"watt_sum": 0.0, "kwh": 0.0},
        "nodes": {},
    }


def joules_delta(
    prev_joules: float | None,
    prev_reset: float | None,
    joules: float,
    reset_time: float,
) -> float:
    if prev_joules is None or prev_reset is None:
        return 0.0
    if reset_time < prev_reset or joules < prev_joules:
        return 0.0
    return max(0.0, joules - prev_joules)


def update_open_bucket(
    open_data: dict[str, Any],
    node_id: str,
    watts: float,
    joules_delta_val: float,
    reachable: bool,
    joules: float | None,
    reset_time: float | None,
) -> None:
    if not reachable:
        return
    open_data["samples"] += 1
    open_data["fleet"]["watt_sum"] += watts
    open_data["fleet"]["kwh"] += joules_delta_val / JOULES_PER_KWH

    nodes = open_data.setdefault("nodes", {})
    node = nodes.setdefault(
        node_id,
        {"watt_sum": 0.0, "kwh": 0.0, "samples": 0, "last_joules": None, "last_reset_time": None},
    )
    node["watt_sum"] += watts
    node["kwh"] += joules_delta_val / JOULES_PER_KWH
    node["samples"] += 1
    if joules is not None:
        node["last_joules"] = joules
    if reset_time is not None:
        node["last_reset_time"] = reset_time


def finalize_sealed(open_data: dict[str, Any]) -> dict[str, Any]:
    samples = max(open_data.get("samples", 0), 1)
    fleet_avg = open_data["fleet"]["watt_sum"] / samples
    nodes_out: dict[str, Any] = {}
    for node_id, node in open_data.get("nodes", {}).items():
        n_samples = max(node.get("samples", 0), 1)
        nodes_out[node_id] = {
            "watt_sum": node.get("watt_sum", 0.0),
            "avg_watts": node.get("watt_sum", 0.0) / n_samples,
            "kwh": node.get("kwh", 0.0),
            "samples": node.get("samples", 0),
        }
    return {
        "bucket": open_data["bucket"],
        "granularity": open_data["granularity"],
        "sealed_at": utc_now_iso(),
        "fleet": {
            "watt_sum": open_data["fleet"]["watt_sum"],
            "samples": open_data.get("samples", 0),
            "avg_watts": fleet_avg,
            "kwh": open_data["fleet"]["kwh"],
        },
        "nodes": nodes_out,
    }


def seal_bucket(open_path: Path, sealed_path: Path, open_data: dict[str, Any]) -> None:
    if sealed_path.exists():
        try:
            existing = json.loads(sealed_path.read_text(encoding="utf-8"))
            open_data["samples"] = open_data.get("samples", 0) + existing["fleet"].get("samples", 0)
            open_data["fleet"]["watt_sum"] += existing["fleet"].get("watt_sum", 0.0)
            open_data["fleet"]["kwh"] += existing["fleet"].get("kwh", 0.0)
            
            e_nodes = existing.get("nodes", {})
            o_nodes = open_data.setdefault("nodes", {})
            for nid, e_node in e_nodes.items():
                o_node = o_nodes.setdefault(nid, {"watt_sum": 0.0, "kwh": 0.0, "samples": 0})
                o_node["watt_sum"] += e_node.get("watt_sum", e_node.get("avg_watts", 0) * e_node.get("samples", 1))
                o_node["samples"] += e_node.get("samples", 0)
                o_node["kwh"] += e_node.get("kwh", 0.0)
        except Exception:
            pass # fallback to overwrite if unparseable
            
    sealed = finalize_sealed(open_data)
    atomic_write_json(sealed_path, sealed)
    if open_path.exists():
        open_path.unlink()


def ensure_open_bucket(open_path: Path, bucket_iso: str, granularity: str) -> dict[str, Any]:
    existing = read_json_file(open_path)
    if existing and existing.get("bucket") == bucket_iso:
        return existing
    data = empty_open_bucket(bucket_iso, granularity)
    atomic_write_json(open_path, data)
    return data


def maybe_seal_buckets(
    paths: dict[str, Path],
    recorded_at: float,
    hourly_retention_days: int,
    daily_retention_days: int,
    meta_path: Path,
) -> list[str]:
    """Seal open buckets when time boundaries cross. Returns list of sealed keys."""
    sealed: list[str] = []
    current_hour_key = bucket_key_hour(recorded_at)
    current_day_key = bucket_key_day(recorded_at)

    hour_open = read_json_file(paths["hourly_open"])
    if hour_open:
        hour_bucket_key = bucket_key_hour(
            datetime.fromisoformat(hour_open["bucket"].replace("Z", "+00:00")).timestamp()
        )
        if hour_bucket_key != current_hour_key:
            sealed_path = paths["hourly_dir"] / f"{hour_bucket_key}.json"
            seal_bucket(paths["hourly_open"], sealed_path, hour_open)
            sealed.append(f"hour:{hour_bucket_key}")

    day_open = read_json_file(paths["daily_open"])
    if day_open:
        day_bucket_key = bucket_key_day(
            datetime.fromisoformat(day_open["bucket"].replace("Z", "+00:00")).timestamp()
        )
        if day_bucket_key != current_day_key:
            sealed_path = paths["daily_dir"] / f"{day_bucket_key}.json"
            seal_bucket(paths["daily_open"], sealed_path, day_open)
            sealed.append(f"day:{day_bucket_key}")

    ensure_open_bucket(paths["hourly_open"], bucket_iso_hour(current_hour_key), "hour")
    ensure_open_bucket(paths["daily_open"], bucket_iso_day(current_day_key), "day")

    prune_old_buckets(paths["hourly_dir"], hourly_retention_days, exclude="_open.json")
    prune_old_buckets(paths["daily_dir"], daily_retention_days, exclude="_open.json")

    meta = read_json_file(meta_path) or {}
    meta["last_sealed_check"] = utc_now_iso()
    atomic_write_json(meta_path, meta)
    return sealed


def seal_all_open(paths: dict[str, Path], meta_path: Path) -> None:
    """Seal any open buckets (graceful shutdown)."""
    hour_open = read_json_file(paths["hourly_open"])
    if hour_open and hour_open.get("samples", 0) > 0:
        ts = datetime.fromisoformat(hour_open["bucket"].replace("Z", "+00:00")).timestamp()
        key = bucket_key_hour(ts)
        seal_bucket(paths["hourly_open"], paths["hourly_dir"] / f"{key}.json", hour_open)

    day_open = read_json_file(paths["daily_open"])
    if day_open and day_open.get("samples", 0) > 0:
        ts = datetime.fromisoformat(day_open["bucket"].replace("Z", "+00:00")).timestamp()
        key = bucket_key_day(ts)
        seal_bucket(paths["daily_open"], paths["daily_dir"] / f"{key}.json", day_open)

    meta = read_json_file(meta_path) or {}
    meta["last_shutdown_seal"] = utc_now_iso()
    atomic_write_json(meta_path, meta)


def prune_old_buckets(directory: Path, retention_days: int, exclude: str) -> None:
    if not directory.exists():
        return
    cutoff = datetime.now(timezone.utc) - timedelta(days=retention_days)
    for path in directory.glob("*.json"):
        if path.name == exclude:
            continue
        try:
            key = path.stem
            if "T" in key:
                dt = datetime.strptime(key, "%Y-%m-%dT%H").replace(tzinfo=timezone.utc)
            else:
                dt = datetime.strptime(key, "%Y-%m-%d").replace(tzinfo=timezone.utc)
        except ValueError:
            continue
        if dt < cutoff:
            path.unlink()


def load_history(
    rollup_dir: Path,
    granularity: str,
    days: int,
) -> list[dict[str, Any]]:
    if not rollup_dir.exists():
        return []
    cutoff = datetime.now(timezone.utc) - timedelta(days=days)
    points: list[dict[str, Any]] = []

    for path in sorted(rollup_dir.glob("*.json")):
        if path.name == "_open.json":
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, OSError):
            continue
        bucket = data.get("bucket", "")
        try:
            dt = datetime.fromisoformat(bucket.replace("Z", "+00:00"))
        except ValueError:
            continue
        if dt < cutoff:
            continue
        points.append(
            {
                "bucket": bucket,
                "granularity": granularity,
                "fleet": data.get("fleet", {}),
                "nodes": data.get("nodes", {}),
                "sealed": True,
            }
        )

    open_path = rollup_dir / "_open.json"
    if open_path.exists():
        try:
            open_data = json.loads(open_path.read_text(encoding="utf-8"))
            if open_data.get("samples", 0) > 0:
                points.append(
                    {
                        "bucket": open_data["bucket"],
                        "granularity": granularity,
                        "fleet": {
                            "avg_watts": open_data["fleet"]["watt_sum"] / open_data["samples"],
                            "kwh": open_data["fleet"]["kwh"],
                        },
                        "nodes": {
                            nid: {
                                "avg_watts": n["watt_sum"] / max(n["samples"], 1),
                                "kwh": n["kwh"],
                                "samples": n["samples"],
                            }
                            for nid, n in open_data.get("nodes", {}).items()
                        },
                        "sealed": False,
                    }
                )
        except (json.JSONDecodeError, OSError, KeyError, ZeroDivisionError):
            pass

    points.sort(key=lambda p: p["bucket"])

    # Deduplicate: if a sealed file and open bucket exist for same time (e.g. after restart), merge them
    deduped: list[dict[str, Any]] = []
    for p in points:
        if deduped and deduped[-1]["bucket"] == p["bucket"]:
            last = deduped[-1]
            # Merge fleet sums for the view
            if "fleet" not in last:
                last["fleet"] = {"avg_watts": 0.0, "kwh": 0.0}
            if "fleet" in p:
                last["fleet"]["kwh"] = last["fleet"].get("kwh", 0.0) + p["fleet"].get("kwh", 0.0)
                if not p.get("sealed", True):
                    last["fleet"]["avg_watts"] = p["fleet"].get("avg_watts", 0.0)
                    last["sealed"] = False
        else:
            deduped.append(p)

    return deduped
