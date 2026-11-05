from __future__ import annotations

from typing import Any

from fastapi import APIRouter, Query, Request

from aggregator import __version__
from aggregator.auth import AuthDep
from aggregator.config import NodesFile, node_metadata_map
from aggregator.rollup import load_history

public_router = APIRouter(prefix="/api/v1/public")
router = APIRouter(prefix="/api/v1", dependencies=[AuthDep])


def _healthz(request: Request) -> dict[str, Any]:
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
        "version": __version__,
        "vendor": "EarthFrame",
    }


def _aggregate_now(request: Request) -> dict[str, Any]:
    pm = request.app.state.persistence
    nodes_file: NodesFile = request.app.state.nodes_file
    meta = node_metadata_map(nodes_file)
    status_by_id = {n["node_id"]: n for n in pm.db.list_node_status()}

    nodes_out = []
    for node in nodes_file.nodes:
        status = status_by_id.get(node.id)
        if status:
            nodes_out.append(
                {
                    "id": node.id,
                    "name": node.display_name,
                    "description": node.description,
                    "reachable": bool(status["reachable"]),
                    "watts": status["watts"],
                    "last_seen": status["last_seen"],
                    "reset_time": status.get("reset_time"),
                    "joules_since_reset": status.get("joules_since_reset"),
                    "error": status["last_error"],
                }
            )
        else:
            nodes_out.append(
                {
                    "id": node.id,
                    "name": node.display_name,
                    "description": node.description,
                    "reachable": False,
                    "watts": None,
                    "last_seen": None,
                    "reset_time": None,
                    "joules_since_reset": None,
                    "error": "not polled yet",
                }
            )

    # Include stale DB rows for removed nodes (history continuity)
    for node_id, status in status_by_id.items():
        if node_id in meta:
            continue
        nodes_out.append(
            {
                "id": node_id,
                "name": node_id,
                "description": None,
                "reachable": bool(status["reachable"]),
                "watts": status["watts"],
                "last_seen": status["last_seen"],
                "reset_time": status.get("reset_time"),
                "joules_since_reset": status.get("joules_since_reset"),
                "error": status["last_error"],
            }
        )

    total_watts = sum(n["watts"] or 0 for n in nodes_out if n["reachable"])
    active = sum(1 for n in nodes_out if n["reachable"])
    return {
        "total_watts": total_watts,
        "active_nodes": active,
        "total_nodes": len(nodes_out),
        "nodes": nodes_out,
    }


def _aggregate_history(
    request: Request,
    granularity: str,
    days: int,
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


def _list_nodes(request: Request, *, include_urls: bool = False) -> dict[str, Any]:
    nodes_file: NodesFile = request.app.state.nodes_file
    nodes_out: list[dict[str, Any]] = []
    for node in nodes_file.nodes:
        entry: dict[str, Any] = {
            "id": node.id,
            "name": node.display_name,
            "description": node.description,
        }
        if include_urls:
            entry["url"] = node.url
        nodes_out.append(entry)
    return {
        "poll_interval_seconds": nodes_file.poll_interval_seconds,
        "nodes": nodes_out,
    }


@public_router.get("/healthz")
def public_healthz(request: Request) -> dict[str, Any]:
    return _healthz(request)


@public_router.get("/aggregate/now")
def public_aggregate_now(request: Request) -> dict[str, Any]:
    return _aggregate_now(request)


@public_router.get("/aggregate/history")
def public_aggregate_history(
    request: Request,
    granularity: str = Query("hour", pattern="^(hour|day)$"),
    days: int = Query(7, ge=1, le=366),
) -> dict[str, Any]:
    return _aggregate_history(request, granularity, days)


@public_router.get("/nodes")
def public_list_nodes(request: Request) -> dict[str, Any]:
    return _list_nodes(request, include_urls=False)


@router.get("/healthz")
def healthz(request: Request) -> dict[str, Any]:
    return _healthz(request)


@router.get("/aggregate/now")
def aggregate_now(request: Request) -> dict[str, Any]:
    return _aggregate_now(request)


@router.get("/aggregate/history")
def aggregate_history(
    request: Request,
    granularity: str = Query("hour", pattern="^(hour|day)$"),
    days: int = Query(7, ge=1, le=366),
) -> dict[str, Any]:
    return _aggregate_history(request, granularity, days)


@router.get("/nodes")
def list_nodes(request: Request) -> dict[str, Any]:
    return _list_nodes(request, include_urls=True)
