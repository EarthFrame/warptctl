from __future__ import annotations

import hmac
import ipaddress
import logging
import threading
import time
from typing import Any

from fastapi import Depends, HTTPException, Request, status

logger = logging.getLogger(__name__)


def get_client_ip(request: Request) -> str:
    forwarded = request.headers.get("X-Forwarded-For")
    if forwarded:
        parts = [p.strip() for p in forwarded.split(",")]
        if parts and parts[0]:
            return parts[0]
    if request.client:
        return request.client.host
    return "127.0.0.1"


def is_ip_allowed(client_ip: str, allowed_ips_str: str) -> bool:
    try:
        ip = ipaddress.ip_address(client_ip)
    except ValueError:
        return False
    for entry in allowed_ips_str.split(","):
        entry = entry.strip()
        if not entry:
            continue
        try:
            if "/" in entry:
                net = ipaddress.ip_network(entry, strict=False)
                if ip in net:
                    return True
            else:
                target_ip = ipaddress.ip_address(entry)
                if ip == target_ip:
                    return True
        except ValueError:
            continue
    return False


class AdminLockoutTracker:
    def __init__(
        self,
        max_failures: int = 5,
        window_secs: float = 300.0,
        lockout_secs: float = 900.0,
    ):
        self.max_failures = max_failures
        self.window_secs = window_secs
        self.lockout_secs = lockout_secs
        self._failures: dict[str, list[float]] = {}
        self._lockouts: dict[str, float] = {}
        self._lock = threading.Lock()

    def check_lockout(self, ip: str) -> float | None:
        now = time.time()
        with self._lock:
            until = self._lockouts.get(ip)
            if until is not None:
                if now < until:
                    return until - now
                del self._lockouts[ip]
                self._failures.pop(ip, None)
            return None

    def record_failure(self, ip: str) -> None:
        now = time.time()
        with self._lock:
            timestamps = [
                t for t in self._failures.get(ip, []) if now - t < self.window_secs
            ]
            timestamps.append(now)
            self._failures[ip] = timestamps
            if len(timestamps) >= self.max_failures:
                self._lockouts[ip] = now + self.lockout_secs

    def record_success(self, ip: str) -> None:
        with self._lock:
            self._failures.pop(ip, None)
            self._lockouts.pop(ip, None)

    def reset(self) -> None:
        with self._lock:
            self._failures.clear()
            self._lockouts.clear()


default_lockout_tracker = AdminLockoutTracker()


def get_admin_token(settings: Any) -> str | None:
    if getattr(settings, "admin_token", None):
        return settings.admin_token
    if getattr(settings, "api_token", None):
        logger.warning(
            "AGGREGATOR_ADMIN_TOKEN not set; falling back to AGGREGATOR_API_TOKEN for admin authentication"
        )
        return settings.api_token
    return None


def optional_bearer_auth(request: Request) -> None:
    settings = request.app.state.settings
    path = request.url.path
    if path.startswith("/api/v1/fleet/join") or path == "/api/v1/ingest":
        return
    if path.startswith("/api/v1/fleet/config"):
        return
    if path in ("/api/v1/healthz", "/api/v1/readyz", "/api/v1/about") or path.startswith("/api/v1/aggregate/"):
        return
    if path.startswith("/api/v1/public"):
        return
    protect_dashboard = settings.protect_dashboard
    if path == "/" and not protect_dashboard:
        return

    auth = request.headers.get("Authorization", "")
    client_ip = get_client_ip(request)

    # Admin routes strictly require a configured admin token and valid Bearer auth
    if path.startswith("/api/v1/admin"):
        # 1. IP Filtering if configured
        admin_allowed_ips = getattr(settings, "admin_allowed_ips", None)
        if admin_allowed_ips and not is_ip_allowed(client_ip, admin_allowed_ips):
            raise HTTPException(
                status_code=status.HTTP_403_FORBIDDEN,
                detail="Client IP not permitted to access admin endpoints",
            )

        # 2. Brute-force Lockout check
        tracker = getattr(
            request.app.state, "admin_lockout_tracker", default_lockout_tracker
        )
        remaining = tracker.check_lockout(client_ip)
        if remaining is not None:
            raise HTTPException(
                status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                detail="Too many failed admin authentication attempts. Please retry later.",
                headers={"Retry-After": str(int(remaining) + 1)},
            )

        # 3. Resolve Admin Token
        admin_token = get_admin_token(settings)
        if not admin_token:
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Admin API token not configured; set AGGREGATOR_ADMIN_TOKEN",
                headers={"WWW-Authenticate": "Bearer"},
            )

        expected = f"Bearer {admin_token}"
        if not auth or not hmac.compare_digest(auth, expected):
            tracker.record_failure(client_ip)
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Invalid or missing admin token",
                headers={"WWW-Authenticate": "Bearer"},
            )

        tracker.record_success(client_ip)
        return

    # Partner /api/v1/* routes: if tokens are configured, Bearer required
    # Both api_token and admin_token can access partner read routes
    valid_tokens = [
        t
        for t in (
            getattr(settings, "api_token", None),
            getattr(settings, "admin_token", None),
        )
        if t
    ]
    if not valid_tokens:
        return
    if not path.startswith("/api/v1"):
        return

    if not auth or not any(
        hmac.compare_digest(auth, f"Bearer {t}") for t in valid_tokens
    ):
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Invalid or missing token",
            headers={"WWW-Authenticate": "Bearer"},
        )


AuthDep = Depends(optional_bearer_auth)
