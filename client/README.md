# Power Client & Workload Measurement

Tools for measuring energy consumption from `warptctl` (or `warpt-power-daemon`).
Designed for tracking energy of computational workflows like genomics pipelines, Nextflow runs, and batch jobs.

---

## Zero-Python Container Execution (Recommended)

When using containers in Nextflow, Docker, or Kubernetes, **no Python is needed inside the container**!

The native `warptctl` binary is compiled statically with musl (zero libc or Python dependencies). You can mount it directly into any container image (Alpine, Debian, Distroless, scratch):

```groovy
// nextflow.config or process definition:
process ALIGN {
    container 'quay.io/biocontainers/bwa:0.7.17'
    containerOptions '-v /usr/local/bin/warptctl:/bin/powermeasure:ro'

    script:
    """
    powermeasure bwa mem ref.fa reads.fq > aligned.sam
    """
}
```

Or with Docker directly:
```bash
docker run --rm \
  -v /usr/local/bin/warptctl:/bin/powermeasure:ro \
  -e POWER_DAEMON_URL=http://host.docker.internal:8080 \
  my-image powermeasure ./run_job.sh
```

---

## Native CLI (`warptctl`)

If you have `warptctl` installed on your machine (`apt install` or `brew install`), all measurement and session commands are built-in:

### Command Wrapping (`warptctl measure` / `powermeasure`)
```bash
warptctl measure -- python training.py
# Or using the alias:
powermeasure python training.py
```

### Multi-Step Session Tracking (`warptctl session`)
For pipelines spanning multiple steps or SLURM job arrays:
```bash
# Step 1: Start tracking
warptctl session start my-batch-job

# Step 2: Check progress anytime
warptctl session status my-batch-job

# Step 3: End and record total energy
warptctl session end my-batch-job
```

---

## Python Library (`client/`)

For Python-based pipelines that import `power_client` programmatically:

```bash
pip install -e client/
```

## The `powermeasure` Wrapper

The `powermeasure` command is designed for use in Docker containers, Nextflow scripts, and CI/CD pipelines. It wraps any command and reports its energy consumption.

```bash
# Basic usage
powermeasure bwa mem ref.fa reads.fq > aligned.sam

# Inside a Docker container (pointing to host daemon)
docker run -e POWER_DAEMON_URL=http://172.17.0.1:8080 my-image \
  powermeasure python training.py
```

After [`scripts/install.sh`](../scripts/install.sh), the daemon listens on `127.0.0.1:8080` by default. For Docker Desktop use `http://host.docker.internal:8080`; see [deploy/FLEET-ONBOARDING.md](../deploy/FLEET-ONBOARDING.md).

It outputs a human-readable summary to `stderr` and a machine-readable JSON object to `stdout`.

## Usage for Workload Tracking

```bash
# Terminal 1: Ensure warptctl daemon is running
warptctl daemon

# Terminal 2: Check current power
warptctl status
# Or using the Python client:
cd client
./power_client.py current
# Output: 245.67

# Get kWh since daemon start
./power_client.py kwh
# Output: 0.001234
```

## Usage for Workload Tracking

### Method 1: Wrap a Single Command (Simple)

Best for one-off commands, Nextflow tasks, or CI jobs:

```bash
# Wrap any command to measure its energy
powermeasure bwa mem ref.fa reads.fq > aligned.sam

# Output (JSON to stdout, summary to stderr):
# {
#   "kilowatt_hours": 0.023456,
#   "watt_hours": 23.456,
#   "joules": 84441.6,
#   "duration_seconds": 3420,
#   "avg_watts": 24.69,
#   "cost_usd": 0.002815
# }
```

### Method 2: Session-Based Tracking (Persistent)

Best for multi-step workflows, long-running jobs, or when you need to survive crashes:

```bash
# Start a session (creates checkpoint file)
./power_client.py start my-genomics-run

# Run your workflow (can be multiple commands, can fail/restart)
nextflow run pipeline.nf
python analyze_results.py

# Check progress without ending session
./power_client.py status my-genomics-run
# {
#   "session_id": "my-genomics-run",
#   "running_seconds": 1847.3,
#   "kilowatt_hours": 0.0123,
#   "avg_watts": 24.1,
#   "current_watts": 28.5
# }

# End and get final result
./power_client.py end my-genomics-run
```

## Python API

### Basic Usage

```python
from power_client import PowerClient, PowerMonitor

# Simple queries
client = PowerClient("http://127.0.0.1:8080")
print(f"Current: {client.watts():.1f} watts")
print(f"Total kWh: {client.kwh_since_reset():.6f}")

# Get full reading
reading = client.current()
print(f"{reading.watts:.1f}W on {reading.hostname}")
```

### Track Energy Over Time

```python
from power_client import PowerClient

client = PowerClient()

# Take a checkpoint
start = client.current()

# ... run your workload ...
import time; time.sleep(60)

# Calculate energy consumed
delta = client.delta(start)
print(f"Consumed: {delta.kilowatt_hours:.6f} kWh")
print(f"Cost: ${delta.cost_at(0.12):.4f}")
print(f"Avg power: {delta.avg_watts:.1f}W")
```

### Persistent Sessions (Survive Restarts)

```python
from power_client import PowerClient, PowerMonitor

client = PowerClient()
monitor = PowerMonitor(client)

# Start session (saves to ~/.cache/power-client/)
monitor.start_session("nextflow-run-2024-01-15")

# Your process could crash here, or you could run multiple commands
# Session survives because checkpoint is on disk

# Later, end the session
result = monitor.end_session("nextflow-run-2024-01-15")
print(f"Total: {result.kilowatt_hours:.6f} kWh")
```

## Use Cases

### Genomics Pipeline (Nextflow)

```bash
#!/bin/bash
# run_with_energy.sh

LABEL=${1:-"genomics-run"}
RATE=${POWER_RATE:-0.12}  # $/kWh from env

# Start tracking
./power_client.py start "$LABEL"

# Run Nextflow
nextflow run nf-core/rnaseq -profile test

# Capture result
ENERGY_JSON=$(./power_client.py end "$LABEL")
KWH=$(echo "$ENERGY_JSON" | python3 -c "import json,sys; print(json.load(sys.stdin)['kilowatt_hours'])")
COST=$(echo "$ENERGY_JSON" | python3 -c "import json,sys; print(json.load(sys.stdin)['cost_usd'])")

# Log to results
echo "Run: $LABEL" >> energy_log.txt
echo "Energy: ${KWH} kWh" >> energy_log.txt
echo "Cost: \$${COST}" >> energy_log.txt
echo "---" >> energy_log.txt
```

### CI/CD Integration

```yaml
# .github/workflows/benchmark.yml
- name: Run with energy measurement
  run: |
    powermeasure pytest tests/ --benchmark-json results.json

    # Or using the Python script directly:
    client/power_client.py wrap -- pytest tests/
```

### SLURM/PBS Job Array

```bash
#!/bin/bash
#SBATCH --array=1-100
#SBATCH --output=job_%a.out

# Each array job gets its own checkpoint
SESSION_ID="array-job-${SLURM_ARRAY_TASK_ID}"

warptctl session start "$SESSION_ID"

# Run your computation
./my_analysis $SLURM_ARRAY_TASK_ID

# Record energy
warptctl session end "$SESSION_ID" >> energy_results.jsonl
# Or with the Python client: client/power_client.py end "$SESSION_ID"
```

### Continuous Monitoring

```python
#!/usr/bin/env python3
"""Monitor energy for a long-running cluster job."""

import time
from power_client import PowerClient

client = PowerClient()
start = client.current()

while True:
    time.sleep(300)  # Every 5 minutes
    delta = client.delta(start)

    # Write to CSV for analysis
    with open("energy_log.csv", "a") as f:
        f.write(f"{time.time()},{delta.duration_seconds},{delta.kilowatt_hours},"
                f"{delta.avg_watts},{delta.cost_at(0.12):.4f}\n")

    print(f"[{time.ctime()}] {delta.kilowatt_hours:.6f} kWh, "
          f"${delta.cost_at(0.12):.4f} so far")
```

## Disk Usage Guarantees

The client is designed to never use excessive disk space:

- **Each checkpoint**: ~200 bytes (JSON with timestamp, joules, hostname)
- **Auto-cleanup**: Use `cleanup --days 7` to remove old checkpoints
- **Location**: `~/.cache/power-client/` (follows XDG spec)
- **Atomic writes**: Checkpoint writes use temp-file-then-rename to prevent corruption

## Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `POWER_DAEMON_URL` | `http://127.0.0.1:8080` | warpt-power-daemon endpoint |
| `POWER_RATE` | `0.12` | Default electricity rate ($/kWh) |

## CLI Reference

```
./power_client.py current                    # Instantaneous watts
./power_client.py kwh                        # kWh since daemon start
./power_client.py cost --rate 0.15          # Cost at $0.15/kWh
./power_client.py wrap -- your-cmd here      # Measure one command
./power_client.py start my-session           # Begin persistent session
./power_client.py status my-session          # Check session progress
./power_client.py end my-session           # End and report
./power_client.py cleanup --days 7          # Remove old checkpoints
```

## Troubleshooting

**"Cannot connect to warpt-power-daemon"**
- Check daemon is running: `curl http://localhost:8080/public/v1/warpt/healthz`
- Verify URL: `export POWER_DAEMON_URL=http://host:port`

**Session not found after restart**
- Checkpoints are in `~/.cache/power-client/`
- Ensure `$HOME` is consistent between commands

**Counter reset during session**
- If daemon restarts, delta calculation falls back to instantaneous watts
- Data isn't lost, just accuracy degrades for that interval
