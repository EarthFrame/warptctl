#!/usr/bin/env python3
"""
Aggregate and summarize energy results from batch jobs.

Processes JSONL files produced by batch_array_tracker.py and produces:
- Total energy across all jobs
- Average per-job energy
- Energy distribution histogram
- Cost estimates

Usage:
    python aggregate_results.py energy_results.jsonl
    python aggregate_results.py --plot energy_results.jsonl
"""

import argparse
import json
import sys
from pathlib import Path
from collections import defaultdict
from statistics import mean, median, stdev


def load_results(filepath: str):
    """Load JSONL results file."""
    results = []
    with open(filepath) as f:
        for line_num, line in enumerate(f, 1):
            try:
                results.append(json.loads(line))
            except json.JSONDecodeError as e:
                print(f"Warning: Invalid JSON on line {line_num}: {e}", file=sys.stderr)
    return results


def summarize(results, rate_per_kwh=0.12):
    """Generate summary statistics."""
    if not results:
        print("No results to summarize")
        return

    energies = [r["energy_kwh"] for r in results]
    durations = [r["duration_seconds"] for r in results]
    powers = [r["avg_watts"] for r in results if "avg_watts" in r]

    total_kwh = sum(energies)
    total_cost = total_kwh * rate_per_kwh
    total_duration = sum(durations)

    print(f"\n{'='*60}")
    print(f"Energy Summary ({len(results)} jobs)")
    print(f"{'='*60}")

    print(f"\nEnergy Consumption:")
    print(f"  Total:     {total_kwh:.6f} kWh ({sum([r['energy_wh'] for r in results]):.2f} Wh)")
    print(f"  Mean:      {mean(energies):.6f} kWh ± {stdev(energies) if len(energies) > 1 else 0:.6f}")
    print(f"  Median:    {median(energies):.6f} kWh")
    print(f"  Min:       {min(energies):.6f} kWh")
    print(f"  Max:       {max(energies):.6f} kWh")

    print(f"\nDuration:")
    print(f"  Total:     {total_duration/3600:.2f} hours")
    print(f"  Mean:      {mean(durations)/60:.1f} minutes")
    print(f"  Median:    {median(durations)/60:.1f} minutes")

    if powers:
        print(f"\nPower Draw:")
        print(f"  Mean:      {mean(powers):.1f}W")
        print(f"  Median:    {median(powers):.1f}W")

    print(f"\nCost (@ ${rate_per_kwh}/kWh):")
    print(f"  Total:     ${total_cost:.4f}")
    print(f"  Mean/job:  ${mean(energies) * rate_per_kwh:.4f}")

    # Efficiency metrics
    if total_duration > 0:
        print(f"\nEfficiency:")
        print(f"  Energy/hour: {total_kwh / (total_duration/3600):.6f} kWh/h")
        print(f"  Energy/job:  {total_kwh / len(results):.6f} kWh")

    # Group by job name if multiple types
    by_job = defaultdict(list)
    for r in results:
        by_job[r.get("job_name", "unknown")].append(r)

    if len(by_job) > 1:
        print(f"\nBy Job Type:")
        for job_name, jobs in sorted(by_job.items()):
            job_energies = [j["energy_kwh"] for j in jobs]
            job_cost = sum(job_energies) * rate_per_kwh
            print(f"  {job_name}: {len(jobs)} jobs, "
                  f"{sum(job_energies):.6f} kWh, ${job_cost:.4f}")

    return {
        "total_kwh": total_kwh,
        "total_cost": total_cost,
        "mean_kwh": mean(energies),
        "num_jobs": len(results),
    }


def plot_distribution(results, output_path=None):
    """Plot energy distribution (if matplotlib available)."""
    try:
        import matplotlib.pyplot as plt
        import numpy as np
    except ImportError:
        print("matplotlib not available, skipping plot")
        return

    energies = [r["energy_kwh"] for r in results]
    durations = [r["duration_seconds"]/60 for r in results]  # minutes

    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(12, 5))

    # Histogram of energy per job
    ax1.hist(energies, bins=20, edgecolor='black', alpha=0.7)
    ax1.set_xlabel('Energy (kWh)')
    ax1.set_ylabel('Number of Jobs')
    ax1.set_title('Energy Distribution per Job')
    ax1.axvline(mean(energies), color='red', linestyle='--', label=f'Mean: {mean(energies):.4f}')
    ax1.legend()

    # Scatter: duration vs energy
    ax2.scatter(durations, energies, alpha=0.5)
    ax2.set_xlabel('Duration (minutes)')
    ax2.set_ylabel('Energy (kWh)')
    ax2.set_title('Duration vs Energy')

    # Add trend line
    if len(energies) > 1:
        z = np.polyfit(durations, energies, 1)
        p = np.poly1d(z)
        x_line = np.linspace(min(durations), max(durations), 100)
        ax2.plot(x_line, p(x_line), "r--", alpha=0.8,
                 label=f'Trend: {z[0]:.6f} kWh/min')
        ax2.legend()

    plt.tight_layout()

    if output_path:
        plt.savefig(output_path, dpi=150, bbox_inches='tight')
        print(f"\nPlot saved to: {output_path}")
    else:
        plt.show()


def main():
    parser = argparse.ArgumentParser(
        description="Aggregate energy results from batch jobs"
    )
    parser.add_argument("input", help="JSONL results file")
    parser.add_argument("--rate", type=float, default=0.12,
                        help="Electricity rate $/kWh")
    parser.add_argument("--plot", nargs="?", const=True, default=False,
                        help="Plot distribution (optionally specify output file)")
    parser.add_argument("--json", action="store_true",
                        help="Output summary as JSON")

    args = parser.parse_args()

    if not Path(args.input).exists():
        print(f"Error: File not found: {args.input}", file=sys.stderr)
        sys.exit(1)

    results = load_results(args.input)
    if not results:
        print("No valid results found")
        sys.exit(1)

    summary_data = summarize(results, args.rate)

    if args.json:
        print(json.dumps(summary_data, indent=2))

    if args.plot:
        plot_path = args.plot if isinstance(args.plot, str) else None
        plot_distribution(results, plot_path)


if __name__ == "__main__":
    main()
