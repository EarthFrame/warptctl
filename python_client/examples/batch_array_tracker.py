#!/usr/bin/env python3
"""
Energy tracking for batch job arrays (SLURM, PBS, SGE).

Usage in job script:
    #SBATCH --array=1-100
    python batch_array_tracker.py --task-id $SLURM_ARRAY_TASK_ID -- python my_script.py

Or for PBS:
    python batch_array_tracker.py --task-id $PBS_ARRAYID -- python my_script.py

Results are appended to a JSONL file for aggregation.
"""

import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path
from datetime import datetime

sys.path.insert(0, str(Path(__file__).parent.parent))

from power_client import PowerClient, PowerMonitor


def main():
    parser = argparse.ArgumentParser(
        description="Track energy for batch array jobs"
    )
    parser.add_argument("--task-id",
                        default=os.environ.get("SLURM_ARRAY_TASK_ID") or
                                os.environ.get("PBS_ARRAYID", "0"),
                        help="Array task ID")
    parser.add_argument("--job-name",
                        default=os.environ.get("SLURM_JOB_NAME", "batch-job"),
                        help="Job name")
    parser.add_argument("--output",
                        default="energy_results.jsonl",
                        help="Output file for results (JSONL format)")
    parser.add_argument("--label", help="Custom session label")
    parser.add_argument("cmd", nargs=argparse.REMAINDER,
                        help="Command to run")

    args = parser.parse_args()

    if args.cmd and args.cmd[0] == "--":
        args.cmd = args.cmd[1:]

    if not args.cmd:
        print("Error: No command provided", file=sys.stderr)
        sys.exit(1)

    # Generate session ID
    session_id = args.label or f"{args.job_name}-{args.task_id}"

    client = PowerClient()
    monitor = PowerMonitor(client)

    # Record job metadata
    job_info = {
        "job_name": args.job_name,
        "task_id": args.task_id,
        "session_id": session_id,
        "start_time": datetime.utcnow().isoformat(),
        "command": args.cmd,
        "slurm_job_id": os.environ.get("SLURM_JOB_ID"),
        "slurm_cluster": os.environ.get("SLURM_CLUSTER_NAME"),
        "hostname": os.uname().nodename,
    }

    # Run with measurement
    result = monitor.measure_command(args.cmd, label=session_id)

    # Build result record
    record = {
        **job_info,
        "end_time": datetime.utcnow().isoformat(),
        "duration_seconds": result.duration_seconds,
        "energy_kwh": result.kilowatt_hours,
        "energy_wh": result.watt_hours,
        "avg_watts": result.avg_watts,
        "hostname_daemon": result.hostname,
    }

    # Append to JSONL file
    with open(args.output, "a") as f:
        f.write(json.dumps(record) + "\n")

    # Also print to stderr for job logs
    print(f"\n[Energy] Task {args.task_id}: {result.kilowatt_hours:.6f} kWh "
          f"({result.avg_watts:.1f}W avg)", file=sys.stderr)

    return 0


if __name__ == "__main__":
    sys.exit(main())
