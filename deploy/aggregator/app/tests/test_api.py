from __future__ import annotations

from fastapi.testclient import TestClient

from aggregator.config import Settings
from aggregator.main import create_app


def test_healthz_and_now(tmp_path):
    settings = Settings(data_dir=tmp_path / "data", nodes_config=tmp_path / "nodes.yaml")
    app = create_app(settings)
    with TestClient(app) as client:
        r = client.get("/api/v1/healthz")
        assert r.status_code == 200
        assert r.json()["status"] in ("ok", "recovering", "degraded")

        r = client.get("/api/v1/aggregate/now")
        assert r.status_code == 200
        body = r.json()
        assert "total_watts" in body
        assert "nodes" in body

        r = client.get("/api/v1/aggregate/history?granularity=hour&days=7")
        assert r.status_code == 200
        assert "points" in r.json()

        r = client.get("/")
        assert r.status_code == 200
        assert "Fleet Power Usage" in r.text
