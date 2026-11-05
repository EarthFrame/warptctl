from __future__ import annotations

import io
import json
import sys
from contextlib import redirect_stdout
from pathlib import Path

from aggregator.cli import build_parser, main
from aggregator.config import Settings
from aggregator.fleet_registry import FleetRegistry
from aggregator.storage import OperationalDB


def run_cli(*args: str) -> tuple[int, str]:
    f = io.StringIO()
    with redirect_stdout(f):
        code = main(list(args))
    return code, f.getvalue()


def test_cli_parser_server():
    parser = build_parser()
    args = parser.parse_args(["server", "--port", "8090", "--host", "127.0.0.1"])
    assert args.command == "server"
    assert args.port == 8090
    assert args.host == "127.0.0.1"


def test_cli_enrollment_issue_and_list(tmp_path: Path):
    data_dir = tmp_path / "data"

    # 1. Issue an enrollment token via CLI
    code, out = run_cli(
        "--data-dir",
        str(data_dir),
        "enrollment",
        "issue",
        "--label",
        "lab-gpu-01",
        "--node-id",
        "gpu-node-01",
        "--json",
    )
    assert code == 0
    res = json.loads(out)
    assert res["label"] == "lab-gpu-01"
    assert res["reserved_node_id"] == "gpu-node-01"
    token_id = res["token_id"]
    token_str = res["enrollment_token"]
    assert token_str.startswith("we_")

    # 2. List enrollment tokens
    code, out = run_cli("--data-dir", str(data_dir), "enrollment", "list", "--json")
    assert code == 0
    tokens = json.loads(out)
    assert len(tokens) == 1
    assert tokens[0]["token_id"] == token_id
    assert tokens[0]["label"] == "lab-gpu-01"


def test_cli_enrollment_revoke(tmp_path: Path):
    data_dir = tmp_path / "data"

    # Issue token
    code, out = run_cli(
        "--data-dir",
        str(data_dir),
        "enrollment",
        "issue",
        "--label",
        "to-revoke",
        "--json",
    )
    assert code == 0
    token_id = json.loads(out)["token_id"]

    # Revoke token
    code, out = run_cli(
        "--data-dir",
        str(data_dir),
        "enrollment",
        "revoke",
        token_id,
    )
    assert code == 0
    assert "Successfully revoked" in out

    # List and confirm revoked status
    code, out = run_cli("--data-dir", str(data_dir), "enrollment", "list", "--json")
    assert code == 0
    tokens = json.loads(out)
    assert tokens[0]["revoked"] == 1


def test_cli_node_management(tmp_path: Path):
    data_dir = tmp_path / "data"
    settings = Settings(data_dir=data_dir)
    data_dir.mkdir(parents=True, exist_ok=True)
    db = OperationalDB(data_dir / "aggregator.db")
    db.connect()
    try:
        db.register_fleet_node(
            node_id="test-node-01",
            secret_hash="fake-hash",
            status="pending",
            push_interval_secs=60,
            push_payload="summary",
        )
    finally:
        db.close()

    # 1. List nodes
    code, out = run_cli("--data-dir", str(data_dir), "node", "list", "--json")
    assert code == 0
    nodes = json.loads(out)
    assert len(nodes) == 1
    assert nodes[0]["node_id"] == "test-node-01"
    assert nodes[0]["status"] == "pending"

    # 2. Approve node
    code, out = run_cli("--data-dir", str(data_dir), "node", "approve", "test-node-01")
    assert code == 0
    assert "status set to 'active'" in out

    # 3. Rotate secret
    code, out = run_cli(
        "--data-dir", str(data_dir), "node", "rotate-secret", "test-node-01", "--json"
    )
    assert code == 0
    rot = json.loads(out)
    assert rot["node_id"] == "test-node-01"
    assert rot["node_secret"].startswith("wn_")

    # 4. Set policy
    code, out = run_cli(
        "--data-dir",
        str(data_dir),
        "node",
        "policy",
        "test-node-01",
        "--interval",
        "30",
        "--payload",
        "full",
    )
    assert code == 0
    assert "Updated policy" in out

    # 5. Revoke node
    code, out = run_cli("--data-dir", str(data_dir), "node", "revoke", "test-node-01")
    assert code == 0
    assert "status set to 'revoked'" in out


def test_cli_config_show_and_set(tmp_path: Path):
    data_dir = tmp_path / "data"

    # 1. Show config
    code, out = run_cli("--data-dir", str(data_dir), "config", "show", "--json")
    assert code == 0
    cfg = json.loads(out)
    assert cfg["port"] == 8090
    assert "default_push_interval_secs" in cfg

    # 2. Set valid config
    code, out = run_cli(
        "--data-dir", str(data_dir), "config", "set", "default_push_interval_secs", "45"
    )
    assert code == 0
    assert "Successfully set default_push_interval_secs = 45" in out

    # 3. Verify it shows updated value
    code, out = run_cli("--data-dir", str(data_dir), "config", "show", "--json")
    assert code == 0
    cfg = json.loads(out)
    assert cfg["default_push_interval_secs"] == 45

    # 4. Set invalid payload
    code, _ = run_cli(
        "--data-dir", str(data_dir), "config", "set", "default_push_payload", "invalid-mode"
    )
    assert code == 1


def test_cli_audit_trail(tmp_path: Path):
    data_dir = tmp_path / "data"

    # Perform action via CLI
    code, out = run_cli(
        "--data-dir",
        str(data_dir),
        "enrollment",
        "issue",
        "--label",
        "audit-check",
        "--json",
    )
    assert code == 0

    # Query audit events
    code, out = run_cli("--data-dir", str(data_dir), "audit", "--json")
    assert code == 0
    events = json.loads(out)
    assert len(events) >= 1
    assert events[0]["client_ip"] == "127.0.0.1 (local CLI)"
    assert events[0]["action"] == "issue_enrollment"
