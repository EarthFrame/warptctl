from __future__ import annotations

from typing import Any

from fastapi import APIRouter, Query, Request

from aggregator.auth import AuthDep
from aggregator.rollup import load_history

router = APIRouter(prefix="/api/v1", dependencies=[AuthDep])


@router.get("/healthz")
def healthz(request: Request) -> dict[str, Any]:
    pm = request.app.state.persistence
    return {
        "status": pm.health.status,
        "message": pm.health.message,
    }


@router.get("/readyz")
def readyz(request: Request) -> dict[str, Any]:
    pm = request.app.state.persistence
    if not pm._running or pm.health.status != "ok":
        from fastapi import HTTPException
        raise HTTPException(status_code=503, detail="service not ready")
    return {"status": "ready"}


@router.get("/about")
def about() -> dict[str, Any]:
    return {
        "service": "warpt-aggregator",
        "version": "0.2.0",
        "vendor": "EarthFrame",
    }


@router.get("/aggregate/now")
def aggregate_now(request: Request) -> dict[str, Any]:
    pm = request.app.state.persistence
    nodes = pm.db.list_node_status()
    total_watts = sum(n["watts"] or 0 for n in nodes if n["reachable"])
    active = sum(1 for n in nodes if n["reachable"])
    return {
        "total_watts": total_watts,
        "active_nodes": active,
        "total_nodes": len(nodes),
        "nodes": [
            {
                "id": n["node_id"],
                "reachable": bool(n["reachable"]),
                "watts": n["watts"],
                "last_seen": n["last_seen"],
                "error": n["last_error"],
            }
            for n in nodes
        ],
    }


@router.get("/aggregate/history")
def aggregate_history(
    request: Request,
    granularity: str = Query("hour", pattern="^(hour|day)$"),
    days: int = Query(7, ge=1, le=366),
) -> dict[str, Any]:
    pm = request.app.state.persistence
    settings = request.app.state.settings
    if granularity == "hour":
        days = min(days, settings.hourly_retention_days)
        db_points = pm.db.get_hourly_rollups(days)
        if db_points:
            return {"granularity": granularity, "days": days, "points": db_points}
        points = load_history(pm.paths["hourly_dir"], "hour", days)
    else:
        days = min(days, settings.daily_retention_days)
        db_points = pm.db.get_daily_rollups(days)
        if db_points:
            return {"granularity": granularity, "days": days, "points": db_points}
        points = load_history(pm.paths["daily_dir"], "day", days)

    series = [
        {
            "bucket": p["bucket"],
            "avg_watts": p["fleet"].get("avg_watts", 0),
            "kwh": p["fleet"].get("kwh", 0),
            "sealed": p.get("sealed", True),
        }
        for p in points
    ]
    return {
        "granularity": granularity,
        "days": days,
        "points": series,
    }
