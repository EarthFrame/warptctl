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
        assert "Warpt" in r.text

        r = client.get("/api/v1/readyz")
        assert r.status_code == 200
        assert r.json()["status"] == "ready"

        r = client.get("/api/v1/about")
        assert r.status_code == 200
        assert r.json()["service"] == "warpt-aggregator"


def test_api_token_from_file(tmp_path):
    token_file = tmp_path / "secret_token.txt"
    token_file.write_text("file-secret-token\n", encoding="utf-8")
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        api_token_file=token_file,
    )
    assert settings.api_token == "file-secret-token"
