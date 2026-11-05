from __future__ import annotations

import hashlib
import hmac
import secrets
import time
import uuid
from typing import Any

from aggregator.config import Settings
from aggregator.storage import OperationalDB


def hash_secret(secret: str) -> str:
    return hashlib.sha256(secret.encode("utf-8")).hexdigest()


def verify_secret(secret: str, secret_hash: str) -> bool:
    return hmac.compare_digest(hash_secret(secret), secret_hash)


def generate_node_id(requested: str | None) -> str:
    if requested and requested.strip():
        safe = "".join(c for c in requested.strip() if c.isalnum() or c in "-_")
        if safe:
            return safe[:64]
    return f"node-{uuid.uuid4().hex[:8]}"


def generate_node_secret() -> str:
    return f"wn_{secrets.token_urlsafe(32)}"


def generate_enrollment_token() -> str:
    return f"we_{secrets.token_urlsafe(24)}"


class FleetRegistry:
    def __init__(self, db: OperationalDB, settings: Settings):
        self.db = db
        self.settings = settings
        self._last_ingest_at: dict[str, float] = {}

    def join(
        self,
        enrollment_token: str,
        node_id: str | None = None,
        push_interval_secs: int | None = None,
        push_payload: str | None = None,
    ) -> dict[str, Any]:
        row = self._validate_enrollment(enrollment_token)
        reserved_node_id = row.get("reserved_node_id")
        enrollment_id = row["token_id"]

        if reserved_node_id:
            if node_id and node_id.strip() and node_id.strip() != reserved_node_id:
                raise ValueError("node_id does not match enrollment")
            nid = reserved_node_id
        else:
            nid = generate_node_id(node_id)
            if self.db.get_fleet_node(nid) is not None:
                raise ValueError(f"node_id '{nid}' is already registered")

        secret = generate_node_secret()
        interval = push_interval_secs or self.settings.default_push_interval_secs
        interval = max(interval, self.settings.min_push_interval_secs)
        payload = push_payload or self.settings.default_push_payload
        if payload not in ("summary", "full", "window"):
            payload = "summary"

        status = "pending" if self.settings.require_node_approval else "active"
        self.db.register_fleet_node(
            node_id=nid,
            secret_hash=hash_secret(secret),
            status=status,
            push_interval_secs=interval,
            push_payload=payload,
        )
        if enrollment_id:
            self.db.consume_enrollment_use(enrollment_id)

        return {
            "node_id": nid,
            "node_secret": secret,
            "status": status,
            "push_interval_secs": interval,
            "push_payload": payload,
            "min_push_interval_secs": self.settings.min_push_interval_secs,
        }

    def _validate_enrollment(self, enrollment_token: str) -> dict[str, Any]:
        token_hash = hash_secret(enrollment_token.strip())
        row = self.db.get_enrollment_by_hash(token_hash)
        if not row:
            raise ValueError("invalid enrollment token")
        if row["revoked"]:
            raise ValueError("enrollment token revoked")
        if row["expires_at"] and time.time() > float(row["expires_at"]):
            raise ValueError("enrollment token expired")
        if row["uses_count"] >= row["max_uses"]:
            raise ValueError("enrollment token exhausted")
        return row

    def create_enrollment(
        self,
        label: str | None,
        reserved_node_id: str | None,
        expires_in_secs: int | None,
        max_uses: int,
    ) -> dict[str, Any]:
        plain = generate_enrollment_token()
        token_id = f"enr-{uuid.uuid4().hex[:12]}"
        expires_at = None
        if expires_in_secs is not None and expires_in_secs > 0:
            expires_at = time.time() + expires_in_secs
        max_uses = max(1, max_uses)
        self.db.create_enrollment_token(
            token_id=token_id,
            token_hash=hash_secret(plain),
            label=label,
            reserved_node_id=reserved_node_id,
            expires_at=expires_at,
            max_uses=max_uses,
        )
        return {
            "token_id": token_id,
            "enrollment_token": plain,
            "label": label,
            "reserved_node_id": reserved_node_id,
            "expires_at": expires_at,
            "max_uses": max_uses,
        }

    def rotate_node_secret(self, node_id: str) -> dict[str, Any]:
        row = self.db.get_fleet_node(node_id)
        if not row:
            raise ValueError("node not found")
        secret = generate_node_secret()
        self.db.rotate_fleet_node_secret(node_id, hash_secret(secret))
        return {"node_id": node_id, "node_secret": secret}

    def authenticate_node(self, node_id: str, bearer: str) -> dict[str, Any] | None:
        row = self.db.get_fleet_node(node_id)
        if not row:
            return None
        if row["status"] == "revoked":
            return None
        exp = row.get("secret_expires_at")
        if exp is not None and time.time() > float(exp):
            return None
        token = bearer.removeprefix("Bearer ").strip()
        if not verify_secret(token, row["secret_hash"]):
            return None
        return dict(row)

    def fleet_config_for_node(self, row: dict[str, Any]) -> dict[str, Any]:
        interval = row.get("desired_push_interval_secs") or row.get("push_interval_secs")
        payload = row.get("desired_push_payload") or row.get("push_payload")
        interval = max(int(interval), self.settings.min_push_interval_secs)
        return {
            "node_id": row["node_id"],
            "status": row["status"],
            "push_interval_secs": interval,
            "push_payload": payload,
            "min_push_interval_secs": self.settings.min_push_interval_secs,
            "allow_remote_policy": True,
        }

    def check_rate_limit(self, node_id: str, declared_interval: int) -> float | None:
        """Return Retry-After seconds if too fast, else None."""
        now = time.time()
        min_interval = max(
            self.settings.min_push_interval_secs,
            min(declared_interval, self.settings.min_push_interval_secs),
        )
        last = self._last_ingest_at.get(node_id, 0.0)
        elapsed = now - last
        if last > 0 and elapsed < min_interval:
            return min_interval - elapsed
        self._last_ingest_at[node_id] = now
        return None

    def normalize_ingest_body(self, body: dict[str, Any]) -> dict[str, Any]:
        """Map ingest JSON to collector poll result shape."""
        total = body.get("total") or {}
        watts = float(body.get("watts", total.get("watts", 0.0)))
        ts = float(body.get("timestamp", time.time()))
        return {
            "reachable": True,
            "watts": watts,
            "timestamp": ts,
            "joules_since_reset": float(
                body.get("joules_since_reset", total.get("joules_since_reset", 0.0))
            ),
            "reset_time": float(body.get("reset_time", 0.0)),
            "error": None,
        }
