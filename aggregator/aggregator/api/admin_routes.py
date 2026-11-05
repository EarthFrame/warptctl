from __future__ import annotations

import logging
from typing import Any

from fastapi import APIRouter, HTTPException, Query, Request, status
from pydantic import BaseModel, Field

from aggregator.auth import AuthDep, get_client_ip
from aggregator.storage import atomic_write_json, read_json_file

logger = logging.getLogger(__name__)
audit_logger = logging.getLogger("aggregator.audit")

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

    client_ip = get_client_ip(request)
    details = body.model_dump(exclude_unset=True)
    pm.db.log_audit_event(
        client_ip=client_ip,
        action="update_node",
        target_id=node_id,
        details=details,
    )
    audit_logger.info("Admin %s updated node %s: %s", client_ip, node_id, details)

    return {"status": "ok", "node_id": node_id}


@admin_router.post("/nodes/{node_id}/rotate-secret")
def admin_rotate_node_secret(request: Request, node_id: str) -> dict[str, Any]:
    reg = request.app.state.fleet_registry
    pm = request.app.state.persistence
    try:
        res = reg.rotate_node_secret(node_id)
        client_ip = get_client_ip(request)
        pm.db.log_audit_event(
            client_ip=client_ip,
            action="rotate_node_secret",
            target_id=node_id,
            details={"node_id": node_id},
        )
        audit_logger.info("Admin %s rotated secret for node %s", client_ip, node_id)
        return res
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
    pm = request.app.state.persistence
    res = reg.create_enrollment(
        body.label,
        body.reserved_node_id,
        body.expires_in_secs,
        body.max_uses,
    )
    client_ip = get_client_ip(request)
    details = {
        "label": body.label,
        "reserved_node_id": body.reserved_node_id,
        "expires_in_secs": body.expires_in_secs,
        "max_uses": body.max_uses,
    }
    pm.db.log_audit_event(
        client_ip=client_ip,
        action="issue_enrollment",
        target_id=res["token_id"],
        details=details,
    )
    audit_logger.info(
        "Admin %s issued enrollment token %s (%s)", client_ip, res["token_id"], details
    )
    return res


@admin_router.delete("/enrollments/{token_id}")
def admin_revoke_enrollment(request: Request, token_id: str) -> dict[str, Any]:
    pm = request.app.state.persistence
    if not pm.db.revoke_enrollment_token(token_id):
        raise HTTPException(status_code=404, detail="enrollment not found")

    client_ip = get_client_ip(request)
    pm.db.log_audit_event(
        client_ip=client_ip,
        action="revoke_enrollment",
        target_id=token_id,
        details={"token_id": token_id},
    )
    audit_logger.info("Admin %s revoked enrollment token %s", client_ip, token_id)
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

    client_ip = get_client_ip(request)
    pm.db.log_audit_event(
        client_ip=client_ip,
        action="update_fleet_settings",
        target_id=None,
        details=updates,
    )
    audit_logger.info("Admin %s updated fleet settings: %s", client_ip, updates)

    return admin_get_fleet_settings(request)


@admin_router.get("/audit")
def admin_get_audit_events(
    request: Request, limit: int = Query(default=100, ge=1, le=1000)
) -> dict[str, Any]:
    pm = request.app.state.persistence
    return {"audit_events": pm.db.get_audit_events(limit=limit)}
