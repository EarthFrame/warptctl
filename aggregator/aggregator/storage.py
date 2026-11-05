from __future__ import annotations

import json
import os
import sqlite3
import threading
import time
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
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
            CREATE TABLE IF NOT EXISTS fleet_nodes (
                node_id TEXT PRIMARY KEY,
                secret_hash TEXT NOT NULL,
                status TEXT NOT NULL,
                source TEXT NOT NULL DEFAULT 'push',
                push_interval_secs INTEGER NOT NULL DEFAULT 60,
                push_payload TEXT NOT NULL DEFAULT 'summary',
                desired_push_interval_secs INTEGER,
                desired_push_payload TEXT,
                created_at REAL NOT NULL,
                secret_expires_at REAL
            );
            CREATE TABLE IF NOT EXISTS enrollment_tokens (
                token_id TEXT PRIMARY KEY,
                token_hash TEXT NOT NULL UNIQUE,
                label TEXT,
                reserved_node_id TEXT,
                expires_at REAL,
                max_uses INTEGER NOT NULL DEFAULT 1,
                uses_count INTEGER NOT NULL DEFAULT 0,
                revoked INTEGER NOT NULL DEFAULT 0,
                created_at REAL NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_enrollment_hash ON enrollment_tokens(token_hash);
            CREATE TABLE IF NOT EXISTS hourly_rollups (
                bucket_time TEXT NOT NULL,
                node_id TEXT NOT NULL,
                avg_watts REAL NOT NULL,
                kwh REAL NOT NULL,
                sample_count INTEGER NOT NULL,
                PRIMARY KEY (bucket_time, node_id)
            );
            CREATE INDEX IF NOT EXISTS idx_hourly_bucket ON hourly_rollups(bucket_time);
            CREATE TABLE IF NOT EXISTS daily_rollups (
                bucket_date TEXT NOT NULL,
                node_id TEXT NOT NULL,
                avg_watts REAL NOT NULL,
                kwh REAL NOT NULL,
                sample_count INTEGER NOT NULL,
                PRIMARY KEY (bucket_date, node_id)
            );
            CREATE INDEX IF NOT EXISTS idx_daily_bucket ON daily_rollups(bucket_date);
            CREATE TABLE IF NOT EXISTS audit_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp REAL NOT NULL,
                client_ip TEXT NOT NULL,
                action TEXT NOT NULL,
                target_id TEXT,
                details TEXT NOT NULL,
                status TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_audit_timestamp ON audit_events(timestamp);
            """
        )
        self._ensure_column("fleet_nodes", "secret_expires_at", "REAL")
        self._conn.execute(
            "INSERT OR IGNORE INTO schema_meta (key, value) VALUES ('schema_version', ?)",
            (str(SCHEMA_VERSION),),
        )
        self._conn.commit()

    def _ensure_column(self, table: str, column: str, coldef: str) -> None:
        assert self._conn is not None
        rows = self._conn.execute(f"PRAGMA table_info({table})").fetchall()
        if column not in {r[1] for r in rows}:
            self._conn.execute(f"ALTER TABLE {table} ADD COLUMN {column} {coldef}")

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

    def register_fleet_node(
        self,
        node_id: str,
        secret_hash: str,
        status: str,
        push_interval_secs: int,
        push_payload: str,
    ) -> None:
        assert self._conn is not None
        now = time.time()
        self._conn.execute(
            """
            INSERT INTO fleet_nodes (
                node_id, secret_hash, status, source, push_interval_secs,
                push_payload, created_at
            ) VALUES (?, ?, ?, 'push', ?, ?, ?)
            ON CONFLICT(node_id) DO UPDATE SET
                secret_hash = excluded.secret_hash,
                status = excluded.status,
                push_interval_secs = excluded.push_interval_secs,
                push_payload = excluded.push_payload
            """,
            (node_id, secret_hash, status, push_interval_secs, push_payload, now),
        )
        self.commit()

    def get_fleet_node(self, node_id: str) -> dict[str, Any] | None:
        assert self._conn is not None
        with self._lock:
            row = self._conn.execute(
                "SELECT * FROM fleet_nodes WHERE node_id = ?", (node_id,)
            ).fetchone()
        return dict(row) if row else None

    def list_fleet_nodes(self) -> list[dict[str, Any]]:
        assert self._conn is not None
        with self._lock:
            rows = self._conn.execute(
                "SELECT * FROM fleet_nodes ORDER BY node_id"
            ).fetchall()
        return [dict(r) for r in rows]

    def update_fleet_node_status(self, node_id: str, status: str) -> None:
        assert self._conn is not None
        self._conn.execute(
            "UPDATE fleet_nodes SET status = ? WHERE node_id = ?",
            (status, node_id),
        )
        self.commit()

    def update_fleet_node_policy(
        self,
        node_id: str,
        desired_push_interval_secs: int | None,
        desired_push_payload: str | None,
    ) -> None:
        assert self._conn is not None
        if desired_push_interval_secs is not None:
            self._conn.execute(
                "UPDATE fleet_nodes SET desired_push_interval_secs = ? WHERE node_id = ?",
                (desired_push_interval_secs, node_id),
            )
        if desired_push_payload is not None:
            self._conn.execute(
                "UPDATE fleet_nodes SET desired_push_payload = ? WHERE node_id = ?",
                (desired_push_payload, node_id),
            )

    def update_fleet_node_secret_expires(
        self, node_id: str, secret_expires_at: float | None
    ) -> None:
        assert self._conn is not None
        self._conn.execute(
            "UPDATE fleet_nodes SET secret_expires_at = ? WHERE node_id = ?",
            (secret_expires_at, node_id),
        )
        self.commit()

    def rotate_fleet_node_secret(self, node_id: str, secret_hash: str) -> None:
        assert self._conn is not None
        self._conn.execute(
            "UPDATE fleet_nodes SET secret_hash = ?, secret_expires_at = NULL WHERE node_id = ?",
            (secret_hash, node_id),
        )
        self.commit()

    def create_enrollment_token(
        self,
        token_id: str,
        token_hash: str,
        label: str | None,
        reserved_node_id: str | None,
        expires_at: float | None,
        max_uses: int,
    ) -> None:
        assert self._conn is not None
        now = time.time()
        self._conn.execute(
            """
            INSERT INTO enrollment_tokens (
                token_id, token_hash, label, reserved_node_id, expires_at,
                max_uses, uses_count, revoked, created_at
            ) VALUES (?, ?, ?, ?, ?, ?, 0, 0, ?)
            """,
            (
                token_id,
                token_hash,
                label,
                reserved_node_id,
                expires_at,
                max_uses,
                now,
            ),
        )
        self.commit()

    def get_enrollment_by_hash(self, token_hash: str) -> dict[str, Any] | None:
        assert self._conn is not None
        with self._lock:
            row = self._conn.execute(
                "SELECT * FROM enrollment_tokens WHERE token_hash = ?",
                (token_hash,),
            ).fetchone()
        return dict(row) if row else None

    def list_enrollment_tokens(self) -> list[dict[str, Any]]:
        assert self._conn is not None
        with self._lock:
            rows = self._conn.execute(
                "SELECT token_id, label, reserved_node_id, expires_at, max_uses, "
                "uses_count, revoked, created_at FROM enrollment_tokens "
                "ORDER BY created_at DESC"
            ).fetchall()
        return [dict(r) for r in rows]

    def revoke_enrollment_token(self, token_id: str) -> bool:
        assert self._conn is not None
        cur = self._conn.execute(
            "UPDATE enrollment_tokens SET revoked = 1 WHERE token_id = ?",
            (token_id,),
        )
        self.commit()
        return cur.rowcount > 0

    def consume_enrollment_use(self, token_id: str) -> None:
        assert self._conn is not None
        self._conn.execute(
            """
            UPDATE enrollment_tokens
            SET uses_count = uses_count + 1,
                revoked = CASE
                    WHEN uses_count + 1 >= max_uses THEN 1
                    ELSE revoked
                END
            WHERE token_id = ?
            """,
            (token_id,),
        )
        self.commit()

    def insert_sample(self, recorded_at: float, poll_seq: int, fleet_watts: float, payload: str) -> None:
        assert self._conn is not None
        self._conn.execute(
            "INSERT INTO samples (recorded_at, poll_seq, fleet_watts, payload) VALUES (?, ?, ?, ?)",
            (recorded_at, poll_seq, fleet_watts, payload),
        )
        cutoff = time.time() - 48 * 3600
        self._conn.execute("DELETE FROM samples WHERE recorded_at < ?", (cutoff,))

    def record_hourly_rollup(
        self, bucket_time: str, node_id: str, watts: float, kwh: float
    ) -> None:
        assert self._conn is not None
        self._conn.execute(
            """
            INSERT INTO hourly_rollups (bucket_time, node_id, avg_watts, kwh, sample_count)
            VALUES (?, ?, ?, ?, 1)
            ON CONFLICT(bucket_time, node_id) DO UPDATE SET
                avg_watts = (avg_watts * sample_count + excluded.avg_watts) / (sample_count + 1),
                kwh = kwh + excluded.kwh,
                sample_count = sample_count + 1
            """,
            (bucket_time, node_id, watts, kwh),
        )
        self.commit()

    def record_daily_rollup(
        self, bucket_date: str, node_id: str, watts: float, kwh: float
    ) -> None:
        assert self._conn is not None
        self._conn.execute(
            """
            INSERT INTO daily_rollups (bucket_date, node_id, avg_watts, kwh, sample_count)
            VALUES (?, ?, ?, ?, 1)
            ON CONFLICT(bucket_date, node_id) DO UPDATE SET
                avg_watts = (avg_watts * sample_count + excluded.avg_watts) / (sample_count + 1),
                kwh = kwh + excluded.kwh,
                sample_count = sample_count + 1
            """,
            (bucket_date, node_id, watts, kwh),
        )
        self.commit()

    def get_hourly_rollups(
        self, days: int, node_id: str = "__fleet__"
    ) -> list[dict[str, Any]]:
        assert self._conn is not None
        cutoff = datetime.now(timezone.utc) - timedelta(days=days)
        cutoff_str = cutoff.strftime("%Y-%m-%dT%H:00:00Z")
        with self._lock:
            rows = self._conn.execute(
                """
                SELECT bucket_time as bucket, avg_watts, kwh, 1 as sealed
                FROM hourly_rollups
                WHERE node_id = ? AND bucket_time >= ?
                ORDER BY bucket_time ASC
                """,
                (node_id, cutoff_str),
            ).fetchall()
        return [dict(r) for r in rows]

    def get_daily_rollups(
        self, days: int, node_id: str = "__fleet__"
    ) -> list[dict[str, Any]]:
        assert self._conn is not None
        cutoff = datetime.now(timezone.utc) - timedelta(days=days)
        cutoff_str = cutoff.strftime("%Y-%m-%d")
        with self._lock:
            rows = self._conn.execute(
                """
                SELECT bucket_date as bucket, avg_watts, kwh, 1 as sealed
                FROM daily_rollups
                WHERE node_id = ? AND bucket_date >= ?
                ORDER BY bucket_date ASC
                """,
                (node_id, cutoff_str),
            ).fetchall()
        return [dict(r) for r in rows]

    def log_audit_event(
        self,
        client_ip: str,
        action: str,
        target_id: str | None,
        details: dict[str, Any] | str,
        status: str = "ok",
    ) -> None:
        assert self._conn is not None
        details_str = json.dumps(details) if isinstance(details, dict) else str(details)
        now = time.time()
        with self._lock:
            self._conn.execute(
                """
                INSERT INTO audit_events (timestamp, client_ip, action, target_id, details, status)
                VALUES (?, ?, ?, ?, ?, ?)
                """,
                (now, client_ip, action, target_id, details_str, status),
            )
            self._conn.commit()

    def get_audit_events(self, limit: int = 100) -> list[dict[str, Any]]:
        assert self._conn is not None
        with self._lock:
            rows = self._conn.execute(
                """
                SELECT id, timestamp, client_ip, action, target_id, details, status
                FROM audit_events
                ORDER BY timestamp DESC
                LIMIT ?
                """,
                (limit,),
            ).fetchall()
        return [dict(r) for r in rows]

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
