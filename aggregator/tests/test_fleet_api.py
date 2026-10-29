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
