from __future__ import annotations

from typing import Any

from fastapi import APIRouter, HTTPException, Request, status
from fastapi.responses import JSONResponse
from pydantic import BaseModel, Field

router = APIRouter(prefix="/api/v1/fleet", tags=["fleet"])


class JoinRequest(BaseModel):
    enrollment_token: str
    node_id: str | None = None
    push_interval_secs: int | None = Field(default=None, ge=1, le=3600)
    push_payload: str | None = None


class IngestRequest(BaseModel):
    node_id: str
    timestamp: float | None = None
    reset_time: float | None = None
    push_interval_secs: int | None = None
    payload_mode: str | None = None
    watts: float | None = None
    joules_since_reset: float | None = None
    total: dict[str, Any] | None = None


def _registry(request: Request):
    return request.app.state.fleet_registry


def _persistence(request: Request):
    return request.app.state.persistence


@router.post("/join")
def fleet_join(request: Request, body: JoinRequest) -> dict[str, Any]:
    reg = _registry(request)
    try:
        return reg.join(
            enrollment_token=body.enrollment_token,
            node_id=body.node_id,
            push_interval_secs=body.push_interval_secs,
            push_payload=body.push_payload,
        )
    except ValueError as e:
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail=str(e)) from e


@router.get("/config")
def fleet_config(request: Request) -> dict[str, Any]:
    auth = request.headers.get("Authorization", "")
    if not auth.startswith("Bearer "):
        raise HTTPException(status_code=401, detail="missing node credentials")
    node_id = request.headers.get("X-Warpt-Node-Id", "").strip()
    if not node_id:
        raise HTTPException(status_code=400, detail="X-Warpt-Node-Id required")
    reg = _registry(request)
    row = reg.authenticate_node(node_id, auth)
    if not row:
        raise HTTPException(status_code=401, detail="invalid node credentials")
    return reg.fleet_config_for_node(row)


@router.post("/ingest")
async def fleet_ingest_on_fleet_path(request: Request, body: IngestRequest) -> dict[str, Any]:
    return await _handle_ingest(request, body)


ingest_router = APIRouter(prefix="/api/v1", tags=["fleet"])


@ingest_router.post("/ingest")
async def fleet_ingest(request: Request, body: IngestRequest) -> dict[str, Any]:
    return await _handle_ingest(request, body)


async def _handle_ingest(request: Request, body: IngestRequest) -> dict[str, Any]:
    auth = request.headers.get("Authorization", "")
    if not auth.startswith("Bearer "):
        raise HTTPException(status_code=401, detail="missing node credentials")
    reg = _registry(request)
    row = reg.authenticate_node(body.node_id, auth)
    if not row:
        raise HTTPException(status_code=401, detail="invalid node credentials")
    if row["status"] == "pending":
        raise HTTPException(status_code=403, detail="node pending approval")
    if row["status"] != "active":
        raise HTTPException(status_code=403, detail="node not active")

    declared = body.push_interval_secs or row.get("push_interval_secs") or 60
    retry = reg.check_rate_limit(body.node_id, int(declared))
    if retry is not None:
        return JSONResponse(
            status_code=429,
            content={"detail": "push too fast", "retry_after_secs": round(retry, 1)},
            headers={"Retry-After": str(int(retry) + 1)},
        )

    pm = _persistence(request)
    result = reg.normalize_ingest_body(body.model_dump(exclude_none=True))
    pm.record_push_ingest(body.node_id, result)
    return {"status": "ok", "node_id": body.node_id}
