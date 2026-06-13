#!/usr/bin/env python3
"""
power-daemon Python Client

Lightweight client for measuring energy consumption from power-daemon.
Designed for tracking energy of computational workloads (genomics, nextflow, etc.)

Minimal disk footprint: only stores checkpoint timestamps and joules readings.
"""

import json
import os
import subprocess
import sys
import time
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import Dict, List, Optional, Tuple, Union
from urllib.request import urlopen, Request
from urllib.error import URLError


@dataclass(frozen=True)
class PowerReading:
    """Snapshot of power and energy at a point in time."""
    timestamp: float
    watts: float
    joules_since_reset: float
    watt_hours_since_reset: float
    hostname: str


@dataclass(frozen=True)
class EnergyDelta:
    """Energy consumed between two readings."""
    start_time: float
    end_time: float
    duration_seconds: float
    joules_consumed: float
    watt_hours: float
    kilowatt_hours: float
    avg_watts: float
    hostname: str

    def cost_at(self, rate_per_kwh: float) -> float:
        """Calculate cost at given electricity rate (e.g., 0.12 for $0.12/kWh)."""
        return self.kilowatt_hours * rate_per_kwh


class PowerClient:
    """HTTP client for power-daemon with minimal resource usage."""

    JOULES_PER_KWH = 3_600_000.0
    JOULES_PER_WH = 3_600.0

    def __init__(self, base_url: str = "http://127.0.0.1:8080"):
        self.base_url = base_url.rstrip("/")
        self._endpoint = f"{self.base_url}/public/v1/warpt/power/metrics"
        self._cache_dir = Path.home() / ".cache" / "power-client"

    def _fetch(self) -> dict:
        """Fetch current metrics from daemon. Raises PowerClientError on failure."""
        try:
            with urlopen(self._endpoint, timeout=10) as response:
                return json.loads(response.read().decode("utf-8"))
        except URLError as e:
            raise PowerClientError(f"Cannot connect to power-daemon at {self.base_url}: {e}")
        except json.JSONDecodeError as e:
            raise PowerClientError(f"Invalid JSON from daemon: {e}")

    def current(self) -> PowerReading:
        """Get current power reading (watts and cumulative energy)."""
        data = self._fetch()
        total = data.get("total", {})
        return PowerReading(
            timestamp=data.get("timestamp", time.time()),
            watts=total.get("watts", 0.0),
            joules_since_reset=total.get("joules_since_reset", 0.0),
            watt_hours_since_reset=total.get("watt_hours_since_reset", 0.0),
            hostname=data.get("hostname", "unknown"),
        )

    def wh_since_reset(self) -> float:
        """Get total watt-hours consumed since daemon start (or last reset)."""
        data = self._fetch()
        return data.get("total", {}).get("watt_hours_since_reset", 0.0)

    def kwh_since_reset(self) -> float:
        """Get total kWh consumed since daemon start (or last reset)."""
        return self.wh_since_reset() / 1000.0

    def watts(self) -> float:
        """Get current instantaneous power draw in watts."""
        return self.current().watts

    def delta(self, checkpoint: PowerReading) -> EnergyDelta:
        """Calculate energy consumed since a checkpoint reading."""
        current = self.current()

        # Handle counter reset (daemon restart)
        if current.joules_since_reset < checkpoint.joules_since_reset:
            # Daemon was restarted, can't compute accurate delta
            # Return zero with note, or could raise
            return EnergyDelta(
                start_time=checkpoint.timestamp,
                end_time=current.timestamp,
                duration_seconds=current.timestamp - checkpoint.timestamp,
                joules_consumed=0.0,
                watt_hours=0.0,
                kilowatt_hours=0.0,
                avg_watts=current.watts,  # Use instantaneous as best estimate
                hostname=current.hostname,
            )

        joules = current.joules_since_reset - checkpoint.joules_since_reset
        duration = current.timestamp - checkpoint.timestamp

        return EnergyDelta(
            start_time=checkpoint.timestamp,
            end_time=current.timestamp,
            duration_seconds=duration,
            joules_consumed=joules,
            watt_hours=joules / self.JOULES_PER_WH,
            kilowatt_hours=joules / self.JOULES_PER_KWH,
            avg_watts=joules / duration if duration > 0 else 0.0,
            hostname=current.hostname,
        )

    def kwh_between(self, start: PowerReading, end: PowerReading) -> float:
        """Get kWh consumed between two readings (handles counter resets gracefully)."""
        delta = self._calculate_delta(start, end)
        return delta.kilowatt_hours

    def _calculate_delta(self, start: PowerReading, end: PowerReading) -> EnergyDelta:
        """Internal delta calculation without network call."""
        if end.joules_since_reset < start.joules_since_reset:
            # Counter was reset between readings
            return EnergyDelta(
                start_time=start.timestamp,
                end_time=end.timestamp,
                duration_seconds=end.timestamp - start.timestamp,
                joules_consumed=0.0,
                watt_hours=0.0,
                kilowatt_hours=0.0,
                avg_watts=end.watts,
                hostname=end.hostname,
            )

        joules = end.joules_since_reset - start.joules_since_reset
        duration = end.timestamp - start.timestamp

        return EnergyDelta(
            start_time=start.timestamp,
            end_time=end.timestamp,
            duration_seconds=duration,
            joules_consumed=joules,
            watt_hours=joules / self.JOULES_PER_WH,
            kilowatt_hours=joules / self.JOULES_PER_KWH,
            avg_watts=joules / duration if duration > 0 else 0.0,
            hostname=end.hostname,
        )

    # -------------------------------------------------------------------------
    # Session tracking (minimal disk usage - just timestamps and joules)
    # -------------------------------------------------------------------------

    def checkpoint_path(self, session_id: str) -> Path:
        """Get path to checkpoint file for a session."""
        safe_id = "".join(c for c in session_id if c.isalnum() or c in "-_")
        self._cache_dir.mkdir(parents=True, exist_ok=True)
        return self._cache_dir / f"checkpoint_{safe_id}.json"

    def save_checkpoint(self, reading: PowerReading, session_id: str) -> Path:
        """Save a checkpoint to disk (minimal: 4 floats + 1 string)."""
        path = self.checkpoint_path(session_id)
        data = {
            "timestamp": reading.timestamp,
            "watts": reading.watts,
            "joules_since_reset": reading.joules_since_reset,
            "watt_hours_since_reset": reading.watt_hours_since_reset,
            "hostname": reading.hostname,
            "saved_at": time.time(),
        }
        # Atomic write to avoid corruption
        tmp_path = path.with_suffix(".tmp")
        tmp_path.write_text(json.dumps(data))
        tmp_path.replace(path)
        return path

    def load_checkpoint(self, session_id: str) -> Optional[PowerReading]:
        """Load a checkpoint from disk. Returns None if not found."""
        path = self.checkpoint_path(session_id)
        if not path.exists():
            return None
        try:
            data = json.loads(path.read_text())
            return PowerReading(
                timestamp=data["timestamp"],
                watts=data["watts"],
                joules_since_reset=data["joules_since_reset"],
                watt_hours_since_reset=data.get("watt_hours_since_reset", data.get("joules_since_reset", 0.0) / 3600.0),
                hostname=data.get("hostname", "unknown"),
            )
        except (json.JSONDecodeError, KeyError):
            return None

    def cleanup_checkpoint(self, session_id: str) -> bool:
        """Remove a checkpoint file. Returns True if file was removed."""
        path = self.checkpoint_path(session_id)
        if path.exists():
            path.unlink()
            return True
        return False

    def cleanup_all(self, max_age_days: Optional[int] = None):
        """Clean up checkpoint files. If max_age_days given, only remove older files."""
        if not self._cache_dir.exists():
            return

        cutoff = time.time() - (max_age_days * 86400) if max_age_days else float("inf")

        for path in self._cache_dir.glob("checkpoint_*.json"):
            try:
                if max_age_days is None or path.stat().st_mtime < cutoff:
                    path.unlink()
            except OSError:
                pass


class PowerClientError(Exception):
    """Error from power-daemon client."""
    pass


class PowerMonitor:
    """High-level interface for monitoring command/workflow energy usage."""

    def __init__(self, client: Optional[PowerClient] = None):
        self.client = client or PowerClient()

    def measure_command(self, cmd: List[str], label: Optional[str] = None) -> EnergyDelta:
        """Run a command and measure its energy consumption.

        Example:
            monitor = PowerMonitor()
            result = monitor.measure_command(["nextflow", "run", "pipeline.nf"])
            print(f"Used {result.kilowatt_hours:.6f} kWh")
        """
        start = self.client.current()
        print(f"[power] Starting measurement: {label or ' '.join(cmd)}", file=sys.stderr)
        print(f"[power] Initial reading: {start.watts:.1f}W", file=sys.stderr)

        try:
            subprocess.run(cmd, check=True)
        finally:
            end = self.client.current()
            delta = self.client._calculate_delta(start, end)
            print(f"[power] Completed: {delta.kilowatt_hours:.6f} kWh "
                  f"({delta.watt_hours:.4f} Wh) in {delta.duration_seconds:.1f}s", file=sys.stderr)

        return delta

    def start_session(self, session_id: str) -> PowerReading:
        """Start a persistent session (survives process restart)."""
        reading = self.client.current()
        path = self.client.save_checkpoint(reading, session_id)
        print(f"[power] Session '{session_id}' started: {reading.watts:.1f}W "
              f"({path.name})", file=sys.stderr)
        return reading

    def end_session(self, session_id: str, cleanup: bool = True) -> Optional[EnergyDelta]:
        """End a session and return energy consumed."""
        checkpoint = self.client.load_checkpoint(session_id)
        if checkpoint is None:
            print(f"[power] Warning: No checkpoint found for '{session_id}'", file=sys.stderr)
            return None

        end = self.client.current()
        delta = self.client._calculate_delta(checkpoint, end)

        if cleanup:
            self.client.cleanup_checkpoint(session_id)

        print(f"[power] Session '{session_id}' ended: {delta.kilowatt_hours:.6f} kWh "
              f"in {delta.duration_seconds:.1f}s", file=sys.stderr)
        return delta

    def session_status(self, session_id: str) -> Optional[Dict]:
        """Get current status of a running session without ending it."""
        checkpoint = self.client.load_checkpoint(session_id)
        if checkpoint is None:
            return None

        current = self.client.current()
        delta = self.client._calculate_delta(checkpoint, current)

        return {
            "session_id": session_id,
            "running_seconds": delta.duration_seconds,
            "kilowatt_hours": delta.kilowatt_hours,
            "watt_hours": delta.watt_hours,
            "avg_watts": delta.avg_watts,
            "current_watts": current.watts,
        }


# -----------------------------------------------------------------------------
# CLI Interface
# -----------------------------------------------------------------------------

def main():
    import argparse

    parser = argparse.ArgumentParser(
        description="Power consumption monitor for computational workflows",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="""
Examples:
  %(prog)s current                    # Show current power draw
  %(prog)s kwh                      # Show kWh since daemon start
  %(prog)s wrap -- nextflow run nf    # Measure nextflow run energy
  %(prog)s start my-job              # Start tracking session
  %(prog)s status my-job             # Check session progress
  %(prog)s end my-job                # End and report session
  %(prog)s cost --rate 0.15          # Current cost at $0.15/kWh
        """
    )
    parser.add_argument(
        "--daemon-url",
        default=os.environ.get("POWER_DAEMON_URL", "http://127.0.0.1:8080"),
        help="power-daemon URL (default: http://127.0.0.1:8080)"
    )
    parser.add_argument(
        "--rate",
        type=float,
        default=0.12,
        help="Electricity rate in $/kWh (default: 0.12)"
    )

    subparsers = parser.add_subparsers(dest="command", help="Commands")

    # current
    subparsers.add_parser("current", help="Show current power draw in watts")

    # kwh
    subparsers.add_parser("kwh", help="Show kWh consumed since daemon start")

    # wh
    subparsers.add_parser("wh", help="Show Wh consumed since daemon start")

    # cost
    cost_parser = subparsers.add_parser("cost", help="Show energy cost")

    # wrap - measure a command
    wrap_parser = subparsers.add_parser("wrap", help="Wrap and measure a command")
    wrap_parser.add_argument("cmd", nargs=argparse.REMAINDER, help="Command to run")

    # start session
    start_parser = subparsers.add_parser("start", help="Start a tracking session")
    start_parser.add_argument("session_id", help="Unique session identifier")

    # status session
    status_parser = subparsers.add_parser("status", help="Check session status")
    status_parser.add_argument("session_id", help="Session identifier")

    # end session
    end_parser = subparsers.add_parser("end", help="End a tracking session")
    end_parser.add_argument("session_id", help="Session identifier")
    end_parser.add_argument("--keep", action="store_true", help="Keep checkpoint file")

    # cleanup
    cleanup_parser = subparsers.add_parser("cleanup", help="Clean up old checkpoints")
    cleanup_parser.add_argument("--days", type=int, help="Remove checkpoints older than N days")

    args = parser.parse_args()

    if not args.command:
        parser.print_help()
        sys.exit(1)

    client = PowerClient(args.daemon_url)
    monitor = PowerMonitor(client)

    try:
        if args.command == "current":
            r = client.current()
            print(f"{r.watts:.2f}")

        elif args.command == "kwh":
            kwh = client.kwh_since_reset()
            print(f"{kwh:.6f}")

        elif args.command == "wh":
            wh = client.wh_since_reset()
            print(f"{wh:.4f}")

        elif args.command == "cost":
            kwh = client.kwh_since_reset()
            cost = kwh * args.rate
            print(f"Energy: {kwh:.6f} kWh")
            print(f"Cost at ${args.rate:.2f}/kWh: ${cost:.4f}")

        elif args.command == "wrap":
            if not args.cmd:
                print("Error: No command specified", file=sys.stderr)
                sys.exit(1)
            result = monitor.measure_command(args.cmd)
            # JSON output for programmatic use
            print(json.dumps({
                "kilowatt_hours": result.kilowatt_hours,
                "watt_hours": result.watt_hours,
                "joules": result.joules_consumed,
                "duration_seconds": result.duration_seconds,
                "avg_watts": result.avg_watts,
                "cost_usd": result.cost_at(args.rate),
            }))

        elif args.command == "start":
            monitor.start_session(args.session_id)

        elif args.command == "status":
            status = monitor.session_status(args.session_id)
            if status:
                print(json.dumps(status, indent=2))
            else:
                print(f"Session '{args.session_id}' not found", file=sys.stderr)
                sys.exit(1)

        elif args.command == "end":
            result = monitor.end_session(args.session_id, cleanup=not args.keep)
            if result:
                print(json.dumps({
                    "kilowatt_hours": result.kilowatt_hours,
                    "watt_hours": result.watt_hours,
                    "joules": result.joules_consumed,
                    "duration_seconds": result.duration_seconds,
                    "avg_watts": result.avg_watts,
                    "cost_usd": result.cost_at(args.rate),
                }))
            else:
                sys.exit(1)

        elif args.command == "cleanup":
            client.cleanup_all(args.days)
            print(f"Cleanup complete")

    except PowerClientError as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)
    except KeyboardInterrupt:
        print("\nInterrupted", file=sys.stderr)
        sys.exit(130)


def powermeasure_main():
    """Standalone entry point for the 'powermeasure' command."""
    import argparse
    parser = argparse.ArgumentParser(
        description="Measure energy consumption of a command",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="""
Example:
  powermeasure bwa mem ref.fa reads.fq
  powermeasure --rate 0.15 -- python training.py
        """
    )
    parser.add_argument(
        "--daemon-url",
        default=os.environ.get("POWER_DAEMON_URL", "http://127.0.0.1:8080"),
        help="power-daemon URL (default: http://127.0.0.1:8080)"
    )
    parser.add_argument(
        "--rate",
        type=float,
        default=0.12,
        help="Electricity rate in $/kWh (default: 0.12)"
    )
    
    # Use parse_known_args to allow passing flags to the wrapped command
    # without requiring the '--' separator (though it's still supported).
    args, cmd = parser.parse_known_args()
    
    if not cmd:
        parser.print_help()
        sys.exit(1)
        
    # Strip the '--' if it was used as the first positional argument
    if cmd[0] == "--":
        cmd = cmd[1:]
        
    if not cmd:
        parser.print_help()
        sys.exit(1)
        
    client = PowerClient(args.daemon_url)
    monitor = PowerMonitor(client)
    
    try:
        result = monitor.measure_command(cmd)
        # Print a human-readable summary to stderr
        print("\n" + "="*40, file=sys.stderr)
        print("ENERGY REPORT", file=sys.stderr)
        print("="*40, file=sys.stderr)
        print(f"Command:    {' '.join(cmd)}", file=sys.stderr)
        print(f"Duration:   {result.duration_seconds:.2f} s", file=sys.stderr)
        print(f"Avg Power:  {result.avg_watts:.2f} W", file=sys.stderr)
        print(f"Total:      {result.joules_consumed:.2f} J", file=sys.stderr)
        print(f"            {result.watt_hours:.4f} Wh", file=sys.stderr)
        print(f"            {result.kilowatt_hours:.6f} kWh", file=sys.stderr)
        print(f"Est. Cost:  ${result.cost_at(args.rate):.4f} (at ${args.rate}/kWh)", file=sys.stderr)
        print("="*40 + "\n", file=sys.stderr)
        
        # Also print JSON to stdout for programmatic capture
        print(json.dumps({
            "command": cmd,
            "kilowatt_hours": result.kilowatt_hours,
            "watt_hours": result.watt_hours,
            "joules": result.joules_consumed,
            "duration_seconds": result.duration_seconds,
            "avg_watts": result.avg_watts,
            "cost_usd": result.cost_at(args.rate),
        }))
    except PowerClientError as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)
    except Exception as e:
        print(f"Unexpected error: {e}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
