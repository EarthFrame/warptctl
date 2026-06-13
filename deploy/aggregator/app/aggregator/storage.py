from __future__ import annotations

import json
import os
import sqlite3
import threading
import time
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterator


SCHEMA_VERSION = 1
JOULES_PER_KWH = 3_600_000.0


@dataclass
class HealthState:
    status: str = "ok"  # ok | degraded | recovering
    message: str = ""


class OperationalDB:
    """SQLite for live state only — no rollup history tables."""

    def __init__(self, db_path: Path):
        self.db_path = db_path
        self._conn: sqlite3.Connection | None = None
        self._lock = threading.Lock()

    def connect(self) -> None:
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._conn = sqlite3.connect(
            self.db_path, timeout=30.0, check_same_thread=False
        )
        self._conn.row_factory = sqlite3.Row
        self._conn.execute("PRAGMA journal_mode=WAL")
        self._conn.execute("PRAGMA synchronous=FULL")
        self._conn.execute("PRAGMA busy_timeout=5000")
        self._init_schema()

    def close(self) -> None:
        if self._conn:
            self._conn.close()
            self._conn = None

    @contextmanager
    def transaction(self) -> Iterator[sqlite3.Connection]:
        assert self._conn is not None
        with self._lock:
            try:
                yield self._conn
                self._conn.commit()
            except Exception:
                self._conn.rollback()
                raise

    def _init_schema(self) -> None:
        assert self._conn is not None
        self._conn.executescript(
            """
            CREATE TABLE IF NOT EXISTS schema_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS node_status (
                node_id TEXT PRIMARY KEY,
                reachable INTEGER NOT NULL,
                watts REAL,
                last_seen REAL,
                last_error TEXT,
                joules_since_reset REAL,
                reset_time REAL
            );
            CREATE TABLE IF NOT EXISTS samples (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                recorded_at REAL NOT NULL,
                poll_seq INTEGER NOT NULL,
                fleet_watts REAL NOT NULL,
                payload TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_samples_recorded ON samples(recorded_at);
            """
        )
        self._conn.execute(
            "INSERT OR IGNORE INTO schema_meta (key, value) VALUES ('schema_version', ?)",
            (str(SCHEMA_VERSION),),
        )
        self._conn.commit()

    def integrity_check(self) -> bool:
        assert self._conn is not None
        with self._lock:
            row = self._conn.execute("PRAGMA integrity_check").fetchone()
        return row is not None and row[0] == "ok"

    def get_meta(self, key: str, default: str | None = None) -> str | None:
        assert self._conn is not None
        with self._lock:
            row = self._conn.execute(
                "SELECT value FROM schema_meta WHERE key = ?", (key,)
            ).fetchone()
        return row[0] if row else default

    def set_meta(self, key: str, value: str) -> None:
        assert self._conn is not None
        self._conn.execute(
            "INSERT INTO schema_meta (key, value) VALUES (?, ?) "
            "ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        )

    def commit(self) -> None:
        assert self._conn is not None
        self._conn.commit()

    def upsert_node_status(
        self,
        node_id: str,
        reachable: bool,
        watts: float | None,
        last_seen: float,
        last_error: str | None,
        joules_since_reset: float | None,
        reset_time: float | None,
    ) -> None:
        assert self._conn is not None
        self._conn.execute(
            """
            INSERT INTO node_status (node_id, reachable, watts, last_seen, last_error,
                                     joules_since_reset, reset_time)
            VALUES (?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(node_id) DO UPDATE SET
                reachable = excluded.reachable,
                watts = excluded.watts,
                last_seen = excluded.last_seen,
                last_error = excluded.last_error,
                joules_since_reset = excluded.joules_since_reset,
                reset_time = excluded.reset_time
            """,
            (
                node_id,
                1 if reachable else 0,
                watts,
                last_seen,
                last_error,
                joules_since_reset,
                reset_time,
            ),
        )

    def list_node_status(self) -> list[dict[str, Any]]:
        assert self._conn is not None
        with self._lock:
            rows = self._conn.execute(
                "SELECT * FROM node_status ORDER BY node_id"
            ).fetchall()
        return [dict(r) for r in rows]

    def insert_sample(self, recorded_at: float, poll_seq: int, fleet_watts: float, payload: str) -> None:
        assert self._conn is not None
        self._conn.execute(
            "INSERT INTO samples (recorded_at, poll_seq, fleet_watts, payload) VALUES (?, ?, ?, ?)",
            (recorded_at, poll_seq, fleet_watts, payload),
        )
        cutoff = time.time() - 48 * 3600
        self._conn.execute("DELETE FROM samples WHERE recorded_at < ?", (cutoff,))

    def backup_to(self, dest: Path) -> None:
        assert self._conn is not None
        dest.parent.mkdir(parents=True, exist_ok=True)
        with self._lock:
            backup = sqlite3.connect(dest)
            try:
                self._conn.backup(backup)
            finally:
                backup.close()


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def bucket_key_hour(ts: float) -> str:
    dt = datetime.fromtimestamp(ts, tz=timezone.utc)
    return dt.strftime("%Y-%m-%dT%H")


def bucket_key_day(ts: float) -> str:
    dt = datetime.fromtimestamp(ts, tz=timezone.utc)
    return dt.strftime("%Y-%m-%d")


def bucket_iso_hour(key: str) -> str:
    return f"{key}:00:00Z"


def bucket_iso_day(key: str) -> str:
    return f"{key}T00:00:00Z"


def atomic_write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    payload = json.dumps(data, separators=(",", ":"), sort_keys=True) + "\n"
    with tmp.open("w", encoding="utf-8") as f:
        f.write(payload)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def read_json_file(path: Path) -> dict[str, Any] | None:
    if not path.exists():
        return None
    with path.open("r", encoding="utf-8") as f:
        return json.loads(f.read())


def append_jsonl(path: Path, record: dict[str, Any]) -> int:
    """Append one JSON line and fsync. Returns new byte offset after write."""
    path.parent.mkdir(parents=True, exist_ok=True)
    line = json.dumps(record, separators=(",", ":"), sort_keys=True) + "\n"
    with path.open("a", encoding="utf-8") as f:
        f.write(line)
        f.flush()
        os.fsync(f.fileno())
        return f.tell()


def validate_jsonl_tail(path: Path) -> int:
    """Truncate a partial final line if present. Returns valid byte length."""
    if not path.exists():
        return 0
    data = path.read_bytes()
    if not data:
        return 0
    if data.endswith(b"\n"):
        return len(data)
    last_nl = data.rfind(b"\n")
    if last_nl == -1:
        path.write_bytes(b"")
        return 0
    path.write_bytes(data[: last_nl + 1])
    return last_nl + 1


def iter_jsonl(path: Path, start_offset: int = 0) -> Iterator[dict[str, Any]]:
    if not path.exists():
        return
    with path.open("r", encoding="utf-8") as f:
        if start_offset:
            f.seek(start_offset)
        for line in f:
            line = line.strip()
            if line:
                yield json.loads(line)
