#!/usr/bin/env python3
"""
Nextflow wrapper with energy tracking.

Usage:
    python nextflow_wrapper.py -profile docker -- run main.nf

This will:
1. Start an energy tracking session
2. Run the Nextflow pipeline
3. Report energy consumed and cost
"""

import argparse
import json
import subprocess
import sys
import time
from pathlib import Path

# Add parent directory to path for standalone usage
sys.path.insert(0, str(Path(__file__).parent.parent))

from power_client import PowerClient, PowerMonitor, PowerClientError


def format_energy(result):
    """Pretty-print energy result."""
    return f"""
╔══════════════════════════════════════════════════════════╗
║              Energy Consumption Report                   ║
╠══════════════════════════════════════════════════════════╣
║  Duration:        {result.duration_seconds/60:.1f} minutes
║  Energy:          {result.watt_hours:.4f} Wh ({result.kilowatt_hours:.6f} kWh)
║  Avg Power:      {result.avg_watts:.1f} W
║  Est. Cost:      ${result.cost_at(0.12):.4f} (@ $0.12/kWh)
╚══════════════════════════════════════════════════════════╝
"""


def main():
    parser = argparse.ArgumentParser(
        description="Run Nextflow with energy tracking",
        epilog="All arguments after -- are passed to Nextflow"
    )
    parser.add_argument("--label", default=f"nextflow-{int(time.time())}",
                        help="Session label for tracking")
    parser.add_argument("--rate", type=float, default=0.12,
                        help="Electricity rate in $/kWh")
    parser.add_argument("--json", action="store_true",
                        help="Output JSON only (for parsing)")
    parser.add_argument("--save-report", metavar="FILE",
                        help="Save full report to JSON file")
    parser.add_argument("--daemon-url",
                        default="http://127.0.0.1:8088",
                        help="warpt-power-daemon URL")
    parser.add_argument("nextflow_args", nargs=argparse.REMAINDER,
                        help="Arguments to pass to nextflow (prefix with --)")

    args = parser.parse_args()

    # Strip leading -- if present
    if args.nextflow_args and args.nextflow_args[0] == "--":
        args.nextflow_args = args.nextflow_args[1:]

    if not args.nextflow_args:
        print("Error: No Nextflow arguments provided", file=sys.stderr)
        parser.print_help()
        sys.exit(1)

    try:
        client = PowerClient(args.daemon_url)
        monitor = PowerMonitor(client)

        # Check daemon is available
        client.current()

    except PowerClientError as e:
        print(f"Error: {e}", file=sys.stderr)
        print("\nIs warpt-power-daemon running? Try:", file=sys.stderr)
        print("  sudo ./target/release/warpt-power-daemon", file=sys.stderr)
        sys.exit(1)

    # Build nextflow command
    cmd = ["nextflow"] + args.nextflow_args

    if not args.json:
        print(f"Starting Nextflow with energy tracking...")
        print(f"Session: {args.label}")
        print(f"Command: {' '.join(cmd)}\n")

    # Run with measurement
    start_time = time.time()
    result = monitor.measure_command(cmd, label=args.label)
    elapsed = time.time() - start_time

    # Build report
    report = {
        "session_id": args.label,
        "command": cmd,
        "duration_seconds": result.duration_seconds,
        "wall_clock_seconds": elapsed,
        "energy": {
            "joules": result.joules_consumed,
            "watt_hours": result.watt_hours,
            "kilowatt_hours": result.kilowatt_hours,
        },
        "power": {
            "avg_watts": result.avg_watts,
        },
        "cost": {
            "rate_per_kwh": args.rate,
            "usd": result.cost_at(args.rate),
        },
        "hostname": result.hostname,
    }

    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(format_energy(result))
        print(f"\nDetails saved to: ~/.cache/power-client/checkpoint_{args.label}.json")

    if args.save_report:
        with open(args.save_report, "w") as f:
            json.dump(report, f, indent=2)
        if not args.json:
            print(f"Full report saved to: {args.save_report}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
