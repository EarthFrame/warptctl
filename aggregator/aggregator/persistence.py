from __future__ import annotations

import json
import logging
import shutil
import sqlite3
import time
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from aggregator.config import Settings, data_paths
from aggregator.rollup import (
    bucket_iso_day,
    bucket_iso_hour,
    bucket_key_day,
    bucket_key_hour,
    ensure_open_bucket,
    joules_delta,
    maybe_seal_buckets,
    seal_all_open,
    update_open_bucket,
)
from aggregator.storage import (
    JOULES_PER_KWH,
    HealthState,
    OperationalDB,
    append_jsonl,
    atomic_write_json,
    iter_jsonl,
    read_json_file,
    utc_now_iso,
    validate_jsonl_tail,
)

logger = logging.getLogger(__name__)


class PersistenceManager:
    def __init__(self, settings: Settings):
        self.settings = settings
        self.paths = data_paths(settings.data_dir)
        self.health = HealthState(status="recovering", message="starting")
        self.db = OperationalDB(self.paths["db"])
        self._prev_joules: dict[str, tuple[float, float]] = {}
        self._poll_seq = 0
        self._running = False

    def _remove_db_files(self) -> None:
        self.paths["db"].unlink(missing_ok=True)
        for suffix in ("-wal", "-shm"):
            self.paths["db"].with_name(self.paths["db"].name + suffix).unlink(missing_ok=True)

    def _connect_db(self) -> None:
        if self.paths["db"].exists():
            try:
                self.db.connect()
                if not self.db.integrity_check():
                    logger.warning("aggregator.db failed integrity_check; recreating")
                    self.db.close()
                    self._remove_db_files()
                    self.db.connect()
            except sqlite3.DatabaseError:
                logger.warning("aggregator.db unreadable; recreating")
                self.db.close()
                self._remove_db_files()
                self.db.connect()
        else:
            self.db.connect()

    def startup(self) -> None:
        for p in (
            self.paths["data_dir"],
            self.paths["hourly_dir"],
            self.paths["daily_dir"],
            self.paths["snapshots"],
        ):
            p.mkdir(parents=True, exist_ok=True)

        meta = read_json_file(self.paths["meta"]) or {}
        if "schema_version" not in meta:
            meta["schema_version"] = 1
            atomic_write_json(self.paths["meta"], meta)

        self._apply_fleet_settings_from_meta(meta)

        valid_len = validate_jsonl_tail(self.paths["events"])
        meta["events_valid_bytes"] = valid_len
        atomic_write_json(self.paths["meta"], meta)

        self._quarantine_bad_rollups(self.paths["hourly_dir"])
        self._quarantine_bad_rollups(self.paths["daily_dir"])

        self._connect_db()
        self._rebuild_open_buckets_if_needed()
        self._replay_jsonl_tail()
        self._running = True
        self.health = HealthState(status="ok")

    def shutdown(self) -> None:
        if not self._running:
            return
        self._running = False
        try:
            seal_all_open(self.paths, self.paths["meta"])
            self._maybe_snapshot_db()
            with self.db.transaction():
                self.db.set_meta("last_shutdown", utc_now_iso())
        finally:
            self.db.close()

    def _apply_fleet_settings_from_meta(self, meta: dict[str, Any]) -> None:
        fs = meta.get("fleet_settings") or {}
        for key in (
            "min_push_interval_secs",
            "default_push_interval_secs",
            "default_push_payload",
            "require_node_approval",
        ):
            if key in fs:
                setattr(self.settings, key, fs[key])

    def _quarantine_bad_rollups(self, directory: Path) -> None:
        quarantine = directory / "_quarantine"
        quarantine.mkdir(exist_ok=True)
        for path in directory.glob("*.json"):
            if path.name == "_open.json":
                continue
            try:
                json.loads(path.read_text(encoding="utf-8"))
            except (json.JSONDecodeError, OSError):
                shutil.move(str(path), str(quarantine / path.name))

    def _rebuild_open_buckets_if_needed(self) -> None:
        now = time.time()
        ensure_open_bucket(
            self.paths["hourly_open"],
            bucket_iso_hour(bucket_key_hour(now)),
            "hour",
        )
        ensure_open_bucket(
            self.paths["daily_open"],
            bucket_iso_day(bucket_key_day(now)),
            "day",
        )

    def _replay_jsonl_tail(self) -> None:
        offset = int(self.db.get_meta("last_event_offset", "0") or "0")
        valid_len = int(
            (read_json_file(self.paths["meta"]) or {}).get("events_valid_bytes", 0)
        )
        if offset > valid_len:
            offset = 0

        for event in iter_jsonl(self.paths["events"], offset):
            self._index_event_to_db(event, update_offset=False)
            self._restore_prev_joules(event)

        with self.db.transaction():
            self.db.set_meta("last_event_offset", str(valid_len))

    def _restore_prev_joules(self, event: dict[str, Any]) -> None:
        for node_id, node in event.get("nodes", {}).items():
            if node.get("reachable") and node.get("joules_since_reset") is not None:
                self._prev_joules[node_id] = (
                    node["joules_since_reset"],
                    node.get("reset_time") or 0.0,
                )

    def _index_event_to_db(self, event: dict[str, Any], update_offset: bool = True) -> None:
        recorded_at = datetime.fromisoformat(
            event["recorded_at"].replace("Z", "+00:00")
        ).timestamp()
        fleet_watts = event.get("fleet_watts", 0.0)
        poll_seq = event.get("poll_seq", 0)

        with self.db.transaction():
            self.db.insert_sample(
                recorded_at, poll_seq, fleet_watts, json.dumps(event, separators=(",", ":"))
            )
            for node_id, node in event.get("nodes", {}).items():
                self.db.upsert_node_status(
                    node_id=node_id,
                    reachable=node.get("reachable", False),
                    watts=node.get("watts"),
                    last_seen=node.get("timestamp", recorded_at),
                    last_error=node.get("error"),
                    joules_since_reset=node.get("joules_since_reset"),
                    reset_time=node.get("reset_time"),
                )
            if update_offset:
                meta = read_json_file(self.paths["meta"]) or {}
                self.db.set_meta(
                    "last_event_offset",
                    str(meta.get("events_valid_bytes", 0)),
                )

    def _status_row_to_result(self, row: dict[str, Any]) -> dict[str, Any]:
        return {
            "reachable": bool(row["reachable"]),
            "watts": row["watts"],
            "timestamp": row["last_seen"],
            "joules_since_reset": row["joules_since_reset"],
            "reset_time": row["reset_time"],
            "error": row["last_error"],
        }

    def _merge_with_existing_status(
        self, updates: dict[str, dict[str, Any]]
    ) -> dict[str, dict[str, Any]]:
        merged: dict[str, dict[str, Any]] = {}
        for row in self.db.list_node_status():
            merged[row["node_id"]] = self._status_row_to_result(row)
        merged.update(updates)
        return merged

    def record_push_ingest(self, node_id: str, result: dict[str, Any]) -> dict[str, Any]:
        from aggregator.collector import fleet_watts

        merged = self._merge_with_existing_status({node_id: result})
        total = fleet_watts(merged)
        return self.record_poll(merged, total)

    def record_poll(
        self,
        node_results: dict[str, dict[str, Any]],
        fleet_watts: float,
    ) -> dict[str, Any]:
        from aggregator.collector import fleet_watts as compute_fleet_watts

        merged = self._merge_with_existing_status(node_results)
        fleet_watts = compute_fleet_watts(merged)
        node_results = merged
        recorded_at = utc_now_iso()
        ts = datetime.fromisoformat(recorded_at.replace("Z", "+00:00")).timestamp()
        self._poll_seq += 1

        event: dict[str, Any] = {
            "event_id": str(uuid.uuid4()),
            "recorded_at": recorded_at,
            "poll_seq": self._poll_seq,
            "fleet_watts": fleet_watts,
            "nodes": {},
        }

        for node_id, result in node_results.items():
            node_event: dict[str, Any] = {
                "reachable": result.get("reachable", False),
                "watts": result.get("watts"),
                "timestamp": result.get("timestamp"),
                "joules_since_reset": result.get("joules_since_reset"),
                "reset_time": result.get("reset_time"),
                "error": result.get("error"),
            }
            if result.get("reachable"):
                prev = self._prev_joules.get(node_id)
                prev_j, prev_r = (prev if prev else (None, None))
                jd = joules_delta(
                    prev_j,
                    prev_r,
                    result["joules_since_reset"],
                    result["reset_time"],
                )
                node_event["joules_delta"] = jd
                self._prev_joules[node_id] = (
                    result["joules_since_reset"],
                    result["reset_time"],
                )
            else:
                node_event["joules_delta"] = 0.0
            event["nodes"][node_id] = node_event

        try:
            append_jsonl(self.paths["events"], event)
            valid_len = self.paths["events"].stat().st_size
            meta = read_json_file(self.paths["meta"]) or {}
            meta["events_valid_bytes"] = valid_len
            atomic_write_json(self.paths["meta"], meta)
        except OSError as e:
            self.health = HealthState(status="degraded", message=f"jsonl write failed: {e}")
            raise

        maybe_seal_buckets(
            self.paths,
            ts,
            self.settings.hourly_retention_days,
            self.settings.daily_retention_days,
            self.paths["meta"],
        )

        hour_open = read_json_file(self.paths["hourly_open"])
        day_open = read_json_file(self.paths["daily_open"])
        if hour_open is None or day_open is None:
            raise RuntimeError("open buckets missing after seal check")

        hour_bucket = bucket_iso_hour(bucket_key_hour(ts))
        day_bucket = bucket_key_day(ts)
        fleet_jd = 0.0

        for node_id, result in node_results.items():
            if not result.get("reachable"):
                continue
            jd = event["nodes"][node_id].get("joules_delta", 0.0)
            fleet_jd += jd
            kwh = jd / JOULES_PER_KWH
            w = float(result.get("watts") or 0.0)
            self.db.record_hourly_rollup(hour_bucket, node_id, w, kwh)
            self.db.record_daily_rollup(day_bucket, node_id, w, kwh)
            update_open_bucket(
                hour_open,
                node_id,
                result["watts"],
                jd,
                True,
                result.get("joules_since_reset"),
                result.get("reset_time"),
            )
            update_open_bucket(
                day_open,
                node_id,
                result["watts"],
                jd,
                True,
                result.get("joules_since_reset"),
                result.get("reset_time"),
            )

        fleet_kwh = fleet_jd / JOULES_PER_KWH
        self.db.record_hourly_rollup(hour_bucket, "__fleet__", float(fleet_watts), fleet_kwh)
        self.db.record_daily_rollup(day_bucket, "__fleet__", float(fleet_watts), fleet_kwh)

        try:
            atomic_write_json(self.paths["hourly_open"], hour_open)
            atomic_write_json(self.paths["daily_open"], day_open)
        except OSError as e:
            self.health = HealthState(status="degraded", message=f"rollup write failed: {e}")

        try:
            self._index_event_to_db(event)
        except Exception as e:
            logger.exception("sqlite index failed")
            self.health = HealthState(status="degraded", message=f"sqlite failed: {e}")

        return event

    def _maybe_snapshot_db(self) -> None:
        meta = read_json_file(self.paths["meta"]) or {}
        last = meta.get("last_db_snapshot")
        now = time.time()
        if last:
            try:
                last_ts = datetime.fromisoformat(last.replace("Z", "+00:00")).timestamp()
            except ValueError:
                last_ts = 0
        else:
            last_ts = 0
        if now - last_ts < self.settings.snapshot_interval_hours * 3600:
            return
        stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        dest = self.paths["snapshots"] / f"aggregator-{stamp}.db"
        self.db.backup_to(dest)
        meta["last_db_snapshot"] = utc_now_iso()
        atomic_write_json(self.paths["meta"], meta)
