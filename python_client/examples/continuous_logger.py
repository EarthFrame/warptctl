#!/usr/bin/env python3
"""
Continuous energy logger for long-running workflows.

Logs power and cumulative energy to CSV at regular intervals.
Useful for:
- Long-running training jobs (ML, genomics)
- Server energy monitoring
- Building energy profiles

Usage:
    python continuous_logger.py --interval 60 --output energy_log.csv &
    ./my_long_running_job
    kill %1  # Stop logger when done
"""

import argparse
import csv
import signal
import sys
import time
from pathlib import Path
from datetime import datetime

sys.path.insert(0, str(Path(__file__).parent.parent))

from power_client import PowerClient, PowerClientError


class ContinuousLogger:
    def __init__(self, output_path: str, interval: int, rate: float):
        self.output_path = output_path
        self.interval = interval
        self.rate = rate
        self.client = PowerClient()
        self.running = True
        self.start_reading = None

        # Setup signal handlers
        signal.signal(signal.SIGINT, self._signal_handler)
        signal.signal(signal.SIGTERM, self._signal_handler)

    def _signal_handler(self, signum, frame):
        print("\nShutting down logger...", file=sys.stderr)
        self.running = False

    def run(self):
        # Get initial reading
        try:
            self.start_reading = self.client.current()
        except PowerClientError as e:
            print(f"Error: {e}", file=sys.stderr)
            sys.exit(1)

        print(f"Logging to: {self.output_path}")
        print(f"Interval: {self.interval}s")
        print(f"Press Ctrl+C to stop\n")

        # Create file with headers if it doesn't exist
        output_file = Path(self.output_path)
        file_exists = output_file.exists()

        with open(output_path, "a", newline="") as f:
            writer = csv.writer(f)

            if not file_exists:
                writer.writerow([
                    "timestamp",
                    "elapsed_seconds",
                    "instant_watts",
                    "avg_watts",
                    "total_kwh",
                    "session_kwh",
                    "session_wh",
                    "cost_usd",
                    "hostname",
                ])

            last_kwh = 0.0

            while self.running:
                try:
                    current = self.client.current()
                    delta = self.client._calculate_delta(self.start_reading, current)

                    # Detect counter resets
                    if current.joules_since_reset < last_kwh * 3_600_000:
                        print("Warning: Daemon counter reset detected", file=sys.stderr)

                    last_kwh = current.joules_since_reset / 3_600_000

                    row = [
                        datetime.utcnow().isoformat(),
                        f"{delta.duration_seconds:.1f}",
                        f"{current.watts:.2f}",
                        f"{delta.avg_watts:.2f}",
                        f"{last_kwh:.6f}",
                        f"{delta.kilowatt_hours:.6f}",
                        f"{delta.watt_hours:.4f}",
                        f"{delta.cost_at(self.rate):.4f}",
                        current.hostname,
                    ]

                    writer.writerow(row)
                    f.flush()  # Ensure data is written

                    # Print progress
                    print(f"\r[{datetime.now().strftime('%H:%M:%S')}] "
                          f"Session: {delta.kilowatt_hours:.6f} kWh, "
                          f"Current: {current.watts:.1f}W, "
                          f"Avg: {delta.avg_watts:.1f}W",
                          end="", file=sys.stderr, flush=True)

                except PowerClientError as e:
                    print(f"\nError reading from daemon: {e}", file=sys.stderr)

                # Sleep with interruptibility
                for _ in range(self.interval):
                    if not self.running:
                        break
                    time.sleep(1)

        # Final summary
        try:
            final = self.client.current()
            delta = self.client._calculate_delta(self.start_reading, final)
            print(f"\n\n{'='*50}", file=sys.stderr)
            print(f"Final Summary:", file=sys.stderr)
            print(f"  Duration: {delta.duration_seconds/60:.1f} minutes", file=sys.stderr)
            print(f"  Energy: {delta.watt_hours:.4f} Wh ({delta.kilowatt_hours:.6f} kWh)", file=sys.stderr)
            print(f"  Avg Power: {delta.avg_watts:.1f}W", file=sys.stderr)
            print(f"  Est Cost: ${delta.cost_at(self.rate):.4f}", file=sys.stderr)
            print(f"  Data saved to: {self.output_path}", file=sys.stderr)
        except PowerClientError:
            pass


def main():
    parser = argparse.ArgumentParser(
        description="Continuous energy logger"
    )
    parser.add_argument("--interval", type=int, default=60,
                        help="Logging interval in seconds (default: 60)")
    parser.add_argument("--output", default="energy_log.csv",
                        help="Output CSV file")
    parser.add_argument("--rate", type=float, default=0.12,
                        help="Electricity rate $/kWh")
    parser.add_argument("--daemon-url",
                        default="http://127.0.0.1:8088")

    args = parser.parse_args()

    logger = ContinuousLogger(args.output, args.interval, args.rate)
    logger.run()


if __name__ == "__main__":
    main()
