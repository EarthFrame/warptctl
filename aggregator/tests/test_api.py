from __future__ import annotations

from pathlib import Path

import yaml
from fastapi.testclient import TestClient

from aggregator.config import Settings
from aggregator.main import create_app


def _write_nodes(path: Path) -> None:
    path.write_text(
        yaml.dump(
            {
                "nodes": [
                    {
                        "id": "gpu-01",
                        "name": "Lab GPU",
                        "description": "8×A100",
                        "url": "https://node1.example.com",
                    }
                ]
            }
        )
    )


def test_healthz_and_now(tmp_path):
    nodes_path = tmp_path / "nodes.yaml"
    _write_nodes(nodes_path)
    settings = Settings(data_dir=tmp_path / "data", nodes_config=nodes_path)
    app = create_app(settings)
    with TestClient(app) as client:
        r = client.get("/api/v1/healthz")
        assert r.status_code == 200
        assert r.json()["status"] in ("ok", "recovering", "degraded")

        r = client.get("/api/v1/aggregate/now")
        assert r.status_code == 200
        body = r.json()
        assert "total_watts" in body
        assert len(body["nodes"]) == 1
        assert body["nodes"][0]["name"] == "Lab GPU"
        assert body["nodes"][0]["description"] == "8×A100"
        assert body["nodes"][0]["error"] == "not polled yet"

        r = client.get("/api/v1/aggregate/history?granularity=hour&days=7")
        assert r.status_code == 200
        assert "points" in r.json()

        r = client.get("/api/v1/nodes")
        assert r.status_code == 200
        nodes = r.json()["nodes"]
        assert nodes[0]["name"] == "Lab GPU"

        r = client.get("/")
        assert r.status_code == 200
        assert "Warpt" in r.text

        r = client.get("/api/v1/readyz")
        assert r.status_code == 200
        assert r.json()["status"] == "ready"

        r = client.get("/api/v1/about")
        assert r.status_code == 200
        assert r.json()["service"] == "warpt-aggregator"


def test_public_routes_work_without_token(tmp_path):
    nodes_path = tmp_path / "nodes.yaml"
    _write_nodes(nodes_path)
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=nodes_path,
        api_token="secret-token",
        protect_dashboard=False,
    )
    app = create_app(settings)
    with TestClient(app) as client:
        r = client.get("/api/v1/public/healthz")
        assert r.status_code == 200

        r = client.get("/api/v1/public/aggregate/now")
        assert r.status_code == 200

        r = client.get("/api/v1/public/nodes")
        assert r.status_code == 200
        public_nodes = r.json()["nodes"]
        assert public_nodes[0]["name"] == "Lab GPU"
        assert "url" not in public_nodes[0]

        # Nodes endpoint with internal URLs requires authentication when api_token is set
        r = client.get("/api/v1/nodes")
        assert r.status_code == 401

        r = client.get("/api/v1/nodes", headers={"Authorization": "Bearer secret-token"})
        assert r.status_code == 200


def test_api_token_from_file(tmp_path):
    token_file = tmp_path / "secret_token.txt"
    token_file.write_text("file-secret-token\n", encoding="utf-8")
    settings = Settings(
        data_dir=tmp_path / "data",
        nodes_config=tmp_path / "nodes.yaml",
        api_token_file=token_file,
    )
    assert settings.api_token == "file-secret-token"
