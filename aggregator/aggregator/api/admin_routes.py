from __future__ import annotations

from typing import Any

from fastapi import APIRouter, HTTPException, Request, status
from pydantic import BaseModel, Field

from aggregator.auth import AuthDep
from aggregator.storage import atomic_write_json, read_json_file

admin_router = APIRouter(prefix="/api/v1/admin", tags=["admin"], dependencies=[AuthDep])


class NodeStatusUpdate(BaseModel):
    status: str | None = None
    desired_push_interval_secs: int | None = None
    desired_push_payload: str | None = None
    secret_expires_at: float | None = None


class EnrollmentCreate(BaseModel):
    label: str | None = None
    reserved_node_id: str | None = None
    expires_in_secs: int | None = Field(default=86400, ge=60, le=365 * 86400)
    max_uses: int = Field(default=1, ge=1, le=100)


class FleetSettingsUpdate(BaseModel):
    default_push_interval_secs: int | None = None
    default_push_payload: str | None = None
    min_push_interval_secs: int | None = None
    require_node_approval: bool | None = None


@admin_router.get("/nodes")
def admin_list_nodes(request: Request) -> dict[str, Any]:
    pm = request.app.state.persistence
    fleet = pm.db.list_fleet_nodes()
    status_rows = {n["node_id"]: n for n in pm.db.list_node_status()}
    nodes = []
    for fn in fleet:
        st = status_rows.get(fn["node_id"], {})
        nodes.append(
            {
                **fn,
                "reachable": bool(st.get("reachable", 0)),
                "watts": st.get("watts"),
                "last_seen": st.get("last_seen"),
                "reset_time": st.get("reset_time"),
                "joules_since_reset": st.get("joules_since_reset"),
            }
        )
    return {"nodes": nodes}


@admin_router.patch("/nodes/{node_id}")
def admin_update_node(
    request: Request, node_id: str, body: NodeStatusUpdate
) -> dict[str, Any]:
    pm = request.app.state.persistence
    row = pm.db.get_fleet_node(node_id)
    if not row:
        raise HTTPException(status_code=404, detail="node not found")
    if body.status:
        if body.status not in ("pending", "active", "revoked"):
            raise HTTPException(status_code=400, detail="invalid status")
        pm.db.update_fleet_node_status(node_id, body.status)
    if body.desired_push_interval_secs is not None or body.desired_push_payload is not None:
        pm.db.update_fleet_node_policy(
            node_id,
            body.desired_push_interval_secs,
            body.desired_push_payload,
        )
    if "secret_expires_at" in body.model_dump(exclude_unset=True):
        pm.db.update_fleet_node_secret_expires(node_id, body.secret_expires_at)
    return {"status": "ok", "node_id": node_id}


@admin_router.post("/nodes/{node_id}/rotate-secret")
def admin_rotate_node_secret(request: Request, node_id: str) -> dict[str, Any]:
    reg = request.app.state.fleet_registry
    try:
        return reg.rotate_node_secret(node_id)
    except ValueError as e:
        raise HTTPException(status_code=404, detail=str(e)) from e


@admin_router.get("/enrollments")
def admin_list_enrollments(request: Request) -> dict[str, Any]:
    pm = request.app.state.persistence
    return {"enrollments": pm.db.list_enrollment_tokens()}


@admin_router.post("/enrollments")
def admin_create_enrollment(
    request: Request, body: EnrollmentCreate
) -> dict[str, Any]:
    reg = request.app.state.fleet_registry
    return reg.create_enrollment(
        body.label,
        body.reserved_node_id,
        body.expires_in_secs,
        body.max_uses,
    )


@admin_router.delete("/enrollments/{token_id}")
def admin_revoke_enrollment(request: Request, token_id: str) -> dict[str, Any]:
    pm = request.app.state.persistence
    if not pm.db.revoke_enrollment_token(token_id):
        raise HTTPException(status_code=404, detail="enrollment not found")
    return {"status": "ok", "token_id": token_id}


@admin_router.get("/fleet")
def admin_get_fleet_settings(request: Request) -> dict[str, Any]:
    s = request.app.state.settings
    return {
        "min_push_interval_secs": s.min_push_interval_secs,
        "default_push_interval_secs": s.default_push_interval_secs,
        "default_push_payload": s.default_push_payload,
        "require_node_approval": s.require_node_approval,
    }


@admin_router.patch("/fleet")
def admin_patch_fleet_settings(
    request: Request, body: FleetSettingsUpdate
) -> dict[str, Any]:
    s = request.app.state.settings
    pm = request.app.state.persistence
    updates = body.model_dump(exclude_unset=True)
    if "default_push_payload" in updates and updates["default_push_payload"] not in (
        "summary",
        "full",
        "window",
    ):
        raise HTTPException(status_code=400, detail="invalid default_push_payload")
    for key, value in updates.items():
        setattr(s, key, value)
    meta = read_json_file(pm.paths["meta"]) or {}
    fleet_meta = meta.setdefault("fleet_settings", {})
    fleet_meta.update(updates)
    atomic_write_json(pm.paths["meta"], meta)
    return admin_get_fleet_settings(request)
