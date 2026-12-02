from __future__ import annotations

import argparse
import datetime
import json
import logging
import sys
import time
from pathlib import Path
from typing import Any

from aggregator.config import Settings, data_paths
from aggregator.fleet_registry import FleetRegistry
from aggregator.storage import OperationalDB, atomic_write_json, read_json_file


def format_ts(ts: float | None) -> str:
    if not ts:
        return "—"
    dt = datetime.datetime.fromtimestamp(ts, tz=datetime.timezone.utc)
    return dt.strftime("%Y-%m-%d %H:%M:%S UTC")


def get_context(
    data_dir_override: str | None = None,
) -> tuple[Settings, OperationalDB, FleetRegistry, dict[str, Path]]:
    if data_dir_override:
        settings = Settings(data_dir=Path(data_dir_override))
    else:
        settings = Settings()

    paths = data_paths(settings.data_dir)
    paths["data_dir"].mkdir(parents=True, exist_ok=True)
    db = OperationalDB(paths["db"])
    db.connect()
    reg = FleetRegistry(db, settings)
    return settings, db, reg, paths


# =============================================================================
# Subcommand Handlers
# =============================================================================


def handle_enrollment_issue(args: argparse.Namespace) -> int:
    settings, db, reg, _ = get_context(args.data_dir)
    try:
        res = reg.create_enrollment(
            label=args.label,
            reserved_node_id=args.node_id,
            expires_in_secs=args.expires,
            max_uses=args.uses,
        )
        db.log_audit_event(
            client_ip="127.0.0.1 (local CLI)",
            action="issue_enrollment",
            target_id=res["token_id"],
            details={
                "label": args.label,
                "reserved_node_id": args.node_id,
                "expires_in_secs": args.expires,
                "max_uses": args.uses,
            },
        )
    finally:
        db.close()

    if args.json:
        print(json.dumps(res, indent=2))
        return 0

    agg_url = (
        args.aggregator_url
        or (f"https://{settings.host}" if settings.host not in ("0.0.0.0", "127.0.0.1") else None)
        or f"http://127.0.0.1:{settings.port}"
    )

    print("=================================================================")
    print("                 NEW FLEET ENROLLMENT TOKEN")
    print("=================================================================")
    print(f"Token:            {res['enrollment_token']}")
    print(f"Token ID:         {res['token_id']}")
    print(f"Label:            {res['label'] or '—'}")
    print(f"Reserved Node ID: {res['reserved_node_id'] or '—'}")
    print(f"Expires:          {format_ts(res['expires_at'])}")
    print(f"Max Uses:         {res['max_uses']}")
    print("-----------------------------------------------------------------")
    print("Run on the target compute node:")
    print(f"  sudo warptctl join --aggregator {agg_url} --token {res['enrollment_token']}")
    print("=================================================================")
    return 0


def handle_enrollment_list(args: argparse.Namespace) -> int:
    _, db, _, _ = get_context(args.data_dir)
    try:
        tokens = db.list_enrollment_tokens()
    finally:
        db.close()

    if args.json:
        print(json.dumps(tokens, indent=2))
        return 0

    if not tokens:
        print("No enrollment tokens found.")
        return 0

    print(
        f"{'TOKEN ID':<18} {'LABEL':<16} {'RESERVED NODE':<16} {'USES':<8} {'EXPIRES':<22} {'STATUS':<10}"
    )
    print("-" * 92)
    now = time.time()
    for t in tokens:
        status = "active"
        if t["revoked"]:
            status = "revoked"
        elif t["expires_at"] and now > float(t["expires_at"]):
            status = "expired"
        elif t["uses_count"] >= t["max_uses"]:
            status = "exhausted"

        uses_str = f"{t['uses_count']}/{t['max_uses']}"
        exp_str = format_ts(t["expires_at"]) if t["expires_at"] else "never"
        label_str = t["label"] or "—"
        res_node = t["reserved_node_id"] or "—"
        print(
            f"{t['token_id']:<18} {label_str:<16} {res_node:<16} {uses_str:<8} {exp_str:<22} {status:<10}"
        )
    return 0


def handle_enrollment_revoke(args: argparse.Namespace) -> int:
    _, db, _, _ = get_context(args.data_dir)
    try:
        ok = db.revoke_enrollment_token(args.token_id)
        if ok:
            db.log_audit_event(
                client_ip="127.0.0.1 (local CLI)",
                action="revoke_enrollment",
                target_id=args.token_id,
                details={"token_id": args.token_id},
            )
    finally:
        db.close()

    if ok:
        print(f"Successfully revoked enrollment token '{args.token_id}'.")
        return 0
    else:
        print(f"Error: Enrollment token '{args.token_id}' not found.", file=sys.stderr)
        return 1


def handle_node_list(args: argparse.Namespace) -> int:
    _, db, _, _ = get_context(args.data_dir)
    try:
        nodes = db.list_fleet_nodes()
        statuses = {s["node_id"]: s for s in db.list_node_status()}
    finally:
        db.close()

    combined = []
    for n in nodes:
        st = statuses.get(n["node_id"], {})
        combined.append(
            {
                **n,
                "reachable": bool(st.get("reachable", 0)),
                "watts": st.get("watts"),
                "last_seen": st.get("last_seen"),
            }
        )

    if args.json:
        print(json.dumps(combined, indent=2))
        return 0

    if not combined:
        print("No fleet nodes registered.")
        return 0

    print(
        f"{'NODE ID':<20} {'STATUS':<10} {'PUSH (s)':<10} {'PAYLOAD':<10} {'WATTS':<10} {'LAST SEEN':<22}"
    )
    print("-" * 84)
    for n in combined:
        watts_str = f"{n['watts']:.1f} W" if n.get("watts") is not None else "—"
        last_str = format_ts(n.get("last_seen"))
        print(
            f"{n['node_id']:<20} {n['status']:<10} {n['push_interval_secs']:<10} {n['push_payload']:<10} {watts_str:<10} {last_str:<22}"
        )
    return 0


def handle_node_approve(args: argparse.Namespace) -> int:
    _, db, _, _ = get_context(args.data_dir)
    try:
        row = db.get_fleet_node(args.node_id)
        if not row:
            print(f"Error: Node '{args.node_id}' not found.", file=sys.stderr)
            return 1
        db.update_fleet_node_status(args.node_id, "active")
        db.log_audit_event(
            client_ip="127.0.0.1 (local CLI)",
            action="update_node",
            target_id=args.node_id,
            details={"status": "active"},
        )
    finally:
        db.close()

    print(f"Node '{args.node_id}' status set to 'active'.")
    return 0


def handle_node_revoke(args: argparse.Namespace) -> int:
    _, db, _, _ = get_context(args.data_dir)
    try:
        row = db.get_fleet_node(args.node_id)
        if not row:
            print(f"Error: Node '{args.node_id}' not found.", file=sys.stderr)
            return 1
        db.update_fleet_node_status(args.node_id, "revoked")
        db.log_audit_event(
            client_ip="127.0.0.1 (local CLI)",
            action="update_node",
            target_id=args.node_id,
            details={"status": "revoked"},
        )
    finally:
        db.close()

    print(f"Node '{args.node_id}' status set to 'revoked'. Ingest pushes from this node will be rejected.")
    return 0


def handle_node_rotate_secret(args: argparse.Namespace) -> int:
    _, db, reg, _ = get_context(args.data_dir)
    try:
        res = reg.rotate_node_secret(args.node_id)
        db.log_audit_event(
            client_ip="127.0.0.1 (local CLI)",
            action="rotate_node_secret",
            target_id=args.node_id,
            details={"node_id": args.node_id},
        )
    except ValueError as e:
        print(f"Error: {e}", file=sys.stderr)
        return 1
    finally:
        db.close()

    if args.json:
        print(json.dumps(res, indent=2))
        return 0

    print("=================================================================")
    print("                    NEW NODE SECRET GENERATED")
    print("=================================================================")
    print(f"Node ID:          {res['node_id']}")
    print(f"New Node Secret:  {res['node_secret']}")
    print("-----------------------------------------------------------------")
    print("Update the secret on the node in /etc/warpt/config.toml:")
    print(f"  sudo warptctl config set fleet.node_secret {res['node_secret']}")
    print("=================================================================")
    return 0


def handle_node_policy(args: argparse.Namespace) -> int:
    if args.interval is None and args.payload is None:
        print("Error: Specify --interval and/or --payload.", file=sys.stderr)
        return 1

    _, db, _, _ = get_context(args.data_dir)
    try:
        row = db.get_fleet_node(args.node_id)
        if not row:
            print(f"Error: Node '{args.node_id}' not found.", file=sys.stderr)
            return 1
        db.update_fleet_node_policy(args.node_id, args.interval, args.payload)
        details = {}
        if args.interval is not None:
            details["desired_push_interval_secs"] = args.interval
        if args.payload is not None:
            details["desired_push_payload"] = args.payload
        db.log_audit_event(
            client_ip="127.0.0.1 (local CLI)",
            action="update_node",
            target_id=args.node_id,
            details=details,
        )
    finally:
        db.close()

    print(f"Updated policy for node '{args.node_id}': {details}")
    print("The node will receive the new policy on its next /fleet/config poll.")
    return 0


def handle_config_show(args: argparse.Namespace) -> int:
    settings, _, _, paths = get_context(args.data_dir)
    meta = read_json_file(paths["meta"]) or {}
    fleet_meta = meta.get("fleet_settings", {})

    cfg = {
        "min_push_interval_secs": fleet_meta.get(
            "min_push_interval_secs", settings.min_push_interval_secs
        ),
        "default_push_interval_secs": fleet_meta.get(
            "default_push_interval_secs", settings.default_push_interval_secs
        ),
        "default_push_payload": fleet_meta.get(
            "default_push_payload", settings.default_push_payload
        ),
        "require_node_approval": fleet_meta.get(
            "require_node_approval", settings.require_node_approval
        ),
        "port": settings.port,
        "host": settings.host,
        "data_dir": str(settings.data_dir),
    }

    if args.json:
        print(json.dumps(cfg, indent=2))
        return 0

    print("=================================================================")
    print("                    FLEET AGGREGATOR CONFIG")
    print("=================================================================")
    for k, v in cfg.items():
        print(f"{k:<30} = {v}")
    print("=================================================================")
    return 0


def handle_config_set(args: argparse.Namespace) -> int:
    valid_keys = {
        "default_push_interval_secs": int,
        "min_push_interval_secs": int,
        "default_push_payload": str,
        "require_node_approval": lambda v: str(v).lower() in ("true", "1", "yes"),
    }

    key = args.key
    raw_val = args.value
    if key not in valid_keys:
        print(
            f"Error: Unknown key '{key}'. Allowed keys: {', '.join(valid_keys.keys())}",
            file=sys.stderr,
        )
        return 1

    try:
        converter = valid_keys[key]
        val = converter(raw_val)
    except Exception as e:
        print(f"Error converting '{raw_val}' for key '{key}': {e}", file=sys.stderr)
        return 1

    if key == "default_push_payload" and val not in ("summary", "full", "window"):
        print("Error: default_push_payload must be 'summary', 'full', or 'window'.", file=sys.stderr)
        return 1

    settings, db, _, paths = get_context(args.data_dir)
    try:
        setattr(settings, key, val)
        meta = read_json_file(paths["meta"]) or {}
        fleet_meta = meta.setdefault("fleet_settings", {})
        fleet_meta[key] = val
        atomic_write_json(paths["meta"], meta)

        db.log_audit_event(
            client_ip="127.0.0.1 (local CLI)",
            action="update_fleet_settings",
            target_id=None,
            details={key: val},
        )
    finally:
        db.close()

    print(f"Successfully set {key} = {val}")
    return 0


def handle_audit_list(args: argparse.Namespace) -> int:
    _, db, _, _ = get_context(args.data_dir)
    try:
        events = db.get_audit_events(limit=args.limit)
    finally:
        db.close()

    if args.json:
        print(json.dumps(events, indent=2))
        return 0

    if not events:
        print("No audit events recorded.")
        return 0

    print(f"{'TIME':<22} {'CLIENT IP':<24} {'ACTION':<22} {'TARGET':<18} {'STATUS':<8}")
    print("-" * 98)
    for ev in events:
        time_str = format_ts(ev["timestamp"])
        ip_str = ev["client_ip"]
        act_str = ev["action"]
        tgt_str = ev["target_id"] or "—"
        status_str = ev["status"]
        print(f"{time_str:<22} {ip_str:<24} {act_str:<22} {tgt_str:<18} {status_str:<8}")
        if args.verbose and ev.get("details"):
            print(f"  Details: {ev['details']}")
    return 0


# =============================================================================
# CLI Parser Setup & Main Entry
# =============================================================================


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="warpt-aggregator",
        description="Warpt Fleet Telemetry Aggregator and Node-Local Administration CLI",
    )
    parser.add_argument(
        "--data-dir",
        metavar="PATH",
        help="Aggregator data directory (overrides AGGREGATOR_DATA_DIR / default /data)",
    )

    subparsers = parser.add_subparsers(dest="command", help="Available management commands")

    # --- server ---
    server_parser = subparsers.add_parser(
        "server", help="Start the aggregator web and telemetry server"
    )
    server_parser.add_argument("--host", help="Bind host (default: AGGREGATOR_HOST / 0.0.0.0)")
    server_parser.add_argument("--port", type=int, help="Bind port (default: AGGREGATOR_PORT / 8090)")

    # --- enrollment ---
    enr_parser = subparsers.add_parser("enrollment", help="Manage node enrollment tokens")
    enr_subs = enr_parser.add_subparsers(dest="subcommand", required=True)

    enr_issue = enr_subs.add_parser("issue", help="Issue a new one-time enrollment token")
    enr_issue.add_argument("--label", help="Human-readable label for this enrollment")
    enr_issue.add_argument("--node-id", help="Optional reserved node identifier")
    enr_issue.add_argument("--expires", type=int, default=86400, help="Expiration in seconds (default: 86400)")
    enr_issue.add_argument("--uses", type=int, default=1, help="Max uses allowed (default: 1)")
    enr_issue.add_argument("--aggregator-url", help="Aggregator base URL for join hint")
    enr_issue.add_argument("--json", action="store_true", help="Output JSON format")

    enr_list = enr_subs.add_parser("list", help="List all enrollment tokens")
    enr_list.add_argument("--json", action="store_true", help="Output JSON format")

    enr_revoke = enr_subs.add_parser("revoke", help="Revoke an enrollment token")
    enr_revoke.add_argument("token_id", help="Token ID (e.g. enr-...) to revoke")

    # --- node ---
    node_parser = subparsers.add_parser("node", help="Manage fleet compute nodes")
    node_subs = node_parser.add_subparsers(dest="subcommand", required=True)

    node_list = node_subs.add_parser("list", help="List all registered nodes and their current status")
    node_list.add_argument("--json", action="store_true", help="Output JSON format")

    node_appr = node_subs.add_parser("approve", help="Approve a pending node to active")
    node_appr.add_argument("node_id", help="Node ID to approve")

    node_revk = node_subs.add_parser("revoke", help="Revoke a node (rejecting its pushes)")
    node_revk.add_argument("node_id", help="Node ID to revoke")

    node_rot = node_subs.add_parser("rotate-secret", help="Rotate push secret for a node")
    node_rot.add_argument("node_id", help="Node ID to rotate secret for")
    node_rot.add_argument("--json", action="store_true", help="Output JSON format")

    node_pol = node_subs.add_parser("policy", help="Update desired push policy for a node")
    node_pol.add_argument("node_id", help="Node ID to configure")
    node_pol.add_argument("--interval", type=int, help="Desired push interval in seconds")
    node_pol.add_argument("--payload", choices=["summary", "full", "window"], help="Desired push payload mode")

    # --- config ---
    cfg_parser = subparsers.add_parser("config", help="Inspect and update fleet default configuration")
    cfg_subs = cfg_parser.add_subparsers(dest="subcommand", required=True)

    cfg_show = cfg_subs.add_parser("show", help="Show current fleet configuration")
    cfg_show.add_argument("--json", action="store_true", help="Output JSON format")

    cfg_set = cfg_subs.add_parser("set", help="Update a fleet configuration setting")
    cfg_set.add_argument("key", help="Setting key name")
    cfg_set.add_argument("value", help="New value to assign")

    # --- audit ---
    aud_parser = subparsers.add_parser("audit", help="Inspect administrative security audit log")
    aud_parser.add_argument("--limit", type=int, default=50, help="Maximum number of events to return (default: 50)")
    aud_parser.add_argument("-v", "--verbose", action="store_true", help="Show event details payload")
    aud_parser.add_argument("--json", action="store_true", help="Output JSON format")

    return parser


def run_server(args: argparse.Namespace) -> int:
    import uvicorn
    from aggregator.main import create_app

    settings = Settings()
    if getattr(args, "data_dir", None):
        settings.data_dir = Path(args.data_dir)
    if getattr(args, "host", None):
        settings.host = args.host
    if getattr(args, "port", None):
        settings.port = args.port

    app = create_app(settings)
    uvicorn.run(app, host=settings.host, port=settings.port, log_level="info")
    return 0


def main(argv: list[str] | None = None) -> int:
    if argv is None:
        argv = sys.argv[1:]

    # Default to running the server if invoked without arguments
    if not argv:
        parser = build_parser()
        args = parser.parse_args(["server"])
        return run_server(args)

    parser = build_parser()
    args = parser.parse_args(argv)

    if args.command in (None, "server"):
        return run_server(args)
    elif args.command == "enrollment":
        if args.subcommand == "issue":
            return handle_enrollment_issue(args)
        elif args.subcommand == "list":
            return handle_enrollment_list(args)
        elif args.subcommand == "revoke":
            return handle_enrollment_revoke(args)
    elif args.command == "node":
        if args.subcommand == "list":
            return handle_node_list(args)
        elif args.subcommand == "approve":
            return handle_node_approve(args)
        elif args.subcommand == "revoke":
            return handle_node_revoke(args)
        elif args.subcommand == "rotate-secret":
            return handle_node_rotate_secret(args)
        elif args.subcommand == "policy":
            return handle_node_policy(args)
    elif args.command == "config":
        if args.subcommand == "show":
            return handle_config_show(args)
        elif args.subcommand == "set":
            return handle_config_set(args)
    elif args.command == "audit":
        return handle_audit_list(args)

    parser.print_help()
    return 1


if __name__ == "__main__":
    sys.exit(main())
