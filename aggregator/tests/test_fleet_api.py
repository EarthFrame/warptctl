from __future__ import annotations

from fastapi.testclient import TestClient

from aggregator.config import Settings
from aggregator.main import create_app


def _create_enrollment(client: TestClient, headers: dict, **kwargs) -> str:
    payload = {
        "label": kwargs.get("label", "lab-01"),
        "reserved_node_id": kwargs.get("reserved_node_id", "lab-01"),
        "expires_in_secs": 3600,
        "max_uses": 1,
    }
    payload.update({k: v for k, v in kwargs.items() if k in payload})
    r = client.post("/api/v1/admin/enrollments", json=payload, headers=headers)
    assert r.status_code == 200
    return r.json()["enrollment_token"]


def test_fleet_join_and_ingest(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        api_token="admin",
        require_node_approval=False,
    )
    app = create_app(settings)
    headers = {"Authorization": "Bearer admin"}
    with TestClient(app) as client:
        token = _create_enrollment(client, headers)
        r = client.post(
            "/api/v1/fleet/join",
            json={"enrollment_token": token, "node_id": "lab-01"},
        )
        assert r.status_code == 200
        body = r.json()
        assert body["node_id"] == "lab-01"
        assert "node_secret" in body

        r = client.post(
            "/api/v1/ingest",
            json={
                "node_id": "lab-01",
                "watts": 120.0,
                "joules_since_reset": 5000.0,
                "reset_time": 1.0,
                "timestamp": 100.0,
                "push_interval_secs": 60,
            },
            headers={"Authorization": f"Bearer {body['node_secret']}"},
        )
        assert r.status_code == 200

        r = client.get("/api/v1/aggregate/now")
        assert r.status_code == 200
        now = r.json()
        assert now["total_watts"] == 120.0
        assert now["active_nodes"] == 1

        r = client.get("/api/v1/aggregate/history?granularity=hour&days=7")
        assert r.status_code == 200
        hist = r.json()
        assert len(hist["points"]) >= 1
        assert hist["points"][0]["avg_watts"] == 120.0


def test_join_invalid_enrollment(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        api_token="admin",
    )
    app = create_app(settings)
    with TestClient(app) as client:
        r = client.post(
            "/api/v1/fleet/join",
            json={"enrollment_token": "we_not-valid"},
        )
        assert r.status_code == 401


def test_enrollment_token_join(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        api_token="admin",
    )
    app = create_app(settings)
    headers = {"Authorization": "Bearer admin"}
    with TestClient(app) as client:
        token = _create_enrollment(
            client, headers, label="lab-02", reserved_node_id="lab-02"
        )

        r = client.post(
            "/api/v1/fleet/join",
            json={"enrollment_token": token, "node_id": "lab-02"},
        )
        assert r.status_code == 200
        body = r.json()
        assert body["node_id"] == "lab-02"

        r = client.post(
            "/api/v1/fleet/join",
            json={"enrollment_token": token},
        )
        assert r.status_code == 401

        r = client.post(
            f"/api/v1/admin/nodes/{body['node_id']}/rotate-secret",
            headers=headers,
        )
        assert r.status_code == 200
        assert "node_secret" in r.json()


def test_admin_patch_fleet_settings(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        api_token="admin-secret",
    )
    app = create_app(settings)
    headers = {"Authorization": "Bearer admin-secret"}
    with TestClient(app) as client:
        r = client.patch(
            "/api/v1/admin/fleet",
            json={"default_push_interval_secs": 90, "require_node_approval": True},
            headers=headers,
        )
        assert r.status_code == 200
        assert r.json()["default_push_interval_secs"] == 90
        assert r.json()["require_node_approval"] is True

        meta = (tmp_path / "data" / "meta.json").read_text(encoding="utf-8")
        assert "fleet_settings" in meta
        assert "90" in meta


def test_admin_routes_reject_when_no_api_token(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        api_token=None,
    )
    app = create_app(settings)
    with TestClient(app) as client:
        r = client.get("/api/v1/admin/nodes")
        assert r.status_code == 401
        r = client.post("/api/v1/admin/enrollments", json={"label": "unauthed"})
        assert r.status_code == 401


def test_node_hijacking_prevented_with_unreserved_token(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        api_token="admin",
    )
    app = create_app(settings)
    headers = {"Authorization": "Bearer admin"}
    with TestClient(app) as client:
        # Node 1 joins with reserved token
        token1 = _create_enrollment(client, headers, label="victim", reserved_node_id="victim-node")
        r = client.post("/api/v1/fleet/join", json={"enrollment_token": token1, "node_id": "victim-node"})
        assert r.status_code == 200

        # Attacker gets a general unreserved enrollment token
        token2 = _create_enrollment(client, headers, label="generic", reserved_node_id=None)

        # Attacker tries to steal/overwrite victim-node's credentials
        r = client.post("/api/v1/fleet/join", json={"enrollment_token": token2, "node_id": "victim-node"})
        assert r.status_code == 401
        assert "already registered" in r.json()["detail"]


def test_admin_role_separation(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        admin_token="super-admin-secret",
        api_token="read-only-partner-secret",
    )
    app = create_app(settings)
    with TestClient(app) as client:
        # 1. Partner key cannot access admin endpoints
        r = client.get(
            "/api/v1/admin/nodes",
            headers={"Authorization": "Bearer read-only-partner-secret"},
        )
        assert r.status_code == 401
        assert "Invalid or missing admin token" in r.json()["detail"]

        # 2. Admin key CAN access admin endpoints
        r = client.get(
            "/api/v1/admin/nodes",
            headers={"Authorization": "Bearer super-admin-secret"},
        )
        assert r.status_code == 200

        # 3. Both keys can access partner read endpoints
        r_part1 = client.get(
            "/api/v1/nodes",
            headers={"Authorization": "Bearer read-only-partner-secret"},
        )
        assert r_part1.status_code == 200

        r_part2 = client.get(
            "/api/v1/nodes",
            headers={"Authorization": "Bearer super-admin-secret"},
        )
        assert r_part2.status_code == 200


def test_admin_lockout_after_repeated_failures(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        admin_token="correct-admin-key",
    )
    app = create_app(settings)
    with TestClient(app) as client:
        # Record 5 failures from client IP (127.0.0.1)
        for _ in range(5):
            r = client.get(
                "/api/v1/admin/nodes",
                headers={"Authorization": "Bearer wrong-token"},
            )
            assert r.status_code == 401

        # 6th attempt is locked out with HTTP 429
        r = client.get(
            "/api/v1/admin/nodes",
            headers={"Authorization": "Bearer correct-admin-key"},
        )
        assert r.status_code == 429
        assert "Retry-After" in r.headers
        assert "Too many failed admin authentication attempts" in r.json()["detail"]


def test_admin_ip_filtering(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        admin_token="secret",
        admin_allowed_ips="10.0.0.0/8, 192.168.1.50",
    )
    app = create_app(settings)
    with TestClient(app) as client:
        # Request from blocked IP
        r = client.get(
            "/api/v1/admin/nodes",
            headers={
                "Authorization": "Bearer secret",
                "X-Forwarded-For": "203.0.113.10",
            },
        )
        assert r.status_code == 403
        assert "Client IP not permitted" in r.json()["detail"]

        # Request from allowed IP
        r = client.get(
            "/api/v1/admin/nodes",
            headers={
                "Authorization": "Bearer secret",
                "X-Forwarded-For": "192.168.1.50",
            },
        )
        assert r.status_code == 200

        # Request from allowed subnet (10.0.0.0/8)
        r = client.get(
            "/api/v1/admin/nodes",
            headers={
                "Authorization": "Bearer secret",
                "X-Forwarded-For": "10.200.5.1",
            },
        )
        assert r.status_code == 200


def test_admin_audit_logging(tmp_path):
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        admin_token="audit-secret",
    )
    app = create_app(settings)
    headers = {
        "Authorization": "Bearer audit-secret",
        "X-Forwarded-For": "198.51.100.42",
    }
    with TestClient(app) as client:
        # 1. Issue enrollment
        r_enr = client.post(
            "/api/v1/admin/enrollments",
            json={"label": "audit-node", "max_uses": 2},
            headers=headers,
        )
        assert r_enr.status_code == 200
        token_id = r_enr.json()["token_id"]

        # 2. Update fleet settings
        r_fl = client.patch(
            "/api/v1/admin/fleet",
            json={"default_push_interval_secs": 45},
            headers=headers,
        )
        assert r_fl.status_code == 200

        # 3. Check audit log endpoint
        r_aud = client.get("/api/v1/admin/audit", headers=headers)
        assert r_aud.status_code == 200
        events = r_aud.json()["audit_events"]
        assert len(events) >= 2

        actions = [e["action"] for e in events]
        assert "issue_enrollment" in actions
        assert "update_fleet_settings" in actions

        issue_ev = next(e for e in events if e["action"] == "issue_enrollment")
        assert issue_ev["client_ip"] == "198.51.100.42"
        assert issue_ev["target_id"] == token_id
        assert issue_ev["status"] == "ok"


