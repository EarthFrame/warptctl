# power-daemon

Minimal node-level power measurement daemon. Reads CPU, GPU, and accelerator
power from whatever sources are available on the host and exposes them over a
simple REST API.

## Platform support

| Platform          | CPU source   | GPU source |
|-------------------|--------------|------------|
| Linux x86 (Intel) | RAPL         | NVML, Intel GPU est. |
| Linux x86 (AMD)   | RAPL         | NVML, AMDGPU |
| Linux ARM (Jetson)| Tegra/INA3221| NVML |
| Linux ARM (RPi)   | cpufreq est. | —          |
| macOS             | powermetrics | powermetrics |
| Windows           | Win API est. | NVML       |

All sources that initialise successfully run simultaneously. On a machine with
both RAPL and an NVIDIA GPU you get readings from both. RAPL now includes an
MSR fallback if sysfs is restricted.

## Python Client

A lightweight Python client is included for tracking energy consumption of
computational workflows (genomics pipelines, ML training, batch jobs):

```bash
cd python_client

# Simple usage
./power_client.py current              # Show current watts
./power_client.py wrap -- nextflow run main.nf  # Measure a command

# Session-based (survives crashes)
./power_client.py start my-run
./my_workflow.sh
./power_client.py end my-run
```

See `python_client/README.md` for full documentation, API usage, and examples
for Nextflow, SLURM job arrays, and continuous monitoring.

## Build

```sh
make release              # CPU sources only
make release-nvidia       # + NVIDIA GPU support (requires CUDA toolkit)
make release-amdgpu       # + AMD GPU support (Linux)
```

Cross-compile for ARM or Windows:
```sh
cargo build --release --target aarch64-unknown-linux-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

### Pre-built binaries

Tagged releases (`v*`) publish static binaries via GitHub Actions — see [`.github/workflows/README.md`](.github/workflows/README.md).

```sh
git tag -a v0.1.0 -m "v0.1.0"
git push origin v0.1.0
```

## Run

```sh
POWER_DAEMON_ADDR=0.0.0.0:8080 ./target/release/power-daemon
```

Environment variables:

| Variable                   | Default         | Description              |
|----------------------------|-----------------|--------------------------|
| `POWER_DAEMON_ADDR`        | `127.0.0.1:8080`| Bind address             |
| `POWER_DAEMON_INTERVAL_MS` | `1000`          | Sample interval (ms)     |
| `RUST_LOG`                 | `info`          | Log level                |
| `CPUFREQ_IDLE_WATTS`       | `1.0`           | cpufreq idle power (RPi) |
| `CPUFREQ_DYNAMIC_WATTS`    | `2.5`           | cpufreq max delta (RPi)  |
| `INTEL_GPU_IDLE_WATTS`     | `0.5`           | Intel iGPU idle power    |
| `INTEL_GPU_DYNAMIC_WATTS`  | `15.0`          | Intel iGPU max delta     |

## Endpoints

```
GET /public/v1/warpt/healthz             Liveness check
GET /public/v1/warpt/power/metrics       Current power (W), cumulative energy (J), and cumulative energy (Wh) in JSON
GET /public/v1/warpt/power/metrics/prometheus  Current power and energy in Prometheus format
GET /public/v1/warpt/power/about         Daemon metadata and active measurement sources
GET /public/v1/warpt/power/openapi.json  OpenAPI 3.1 specification
GET /public/v1/warpt/power/help          Human-readable API reference
```

## Quick start

```sh
# Current total node power (JSON)
curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .total.watts

# Current total node power (Prometheus)
curl -s http://localhost:8080/public/v1/warpt/power/metrics/prometheus | grep node_power_watts

# Average power over 60 seconds
J1=$(curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .total.joules_since_reset)
T1=$(curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .timestamp)
sleep 60
J2=$(curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .total.joules_since_reset)
T2=$(curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .timestamp)
echo "scale=1; ($J2 - $J1) / ($T2 - $T1)" | bc

# What sources are active on this node?
curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .measurement_sources
```

## Energy consumption (Watt-hours / kilowatt-hours)

The daemon tracks cumulative energy in joules since startup (or since the last counter reset). To calculate energy consumption over any time window:

**Watt-hours (Wh) over a time span:**
```sh
#!/bin/bash
# Measure energy consumption for a specific duration

DURATION_MINUTES=${1:-60}
ENDPOINT="http://localhost:8080/public/v1/warpt/power/metrics"

# Capture initial reading
INITIAL=$(curl -s "$ENDPOINT")
J1=$(echo "$INITIAL" | jq .total.joules_since_reset)
T1=$(echo "$INITIAL" | jq .timestamp)
echo "Starting measurement at $(date)"
echo "Initial energy: $J1 joules"

# Wait for the specified duration
sleep $((DURATION_MINUTES * 60))

# Capture final reading
FINAL=$(curl -s "$ENDPOINT")
J2=$(echo "$FINAL" | jq .total.joules_since_reset)
T2=$(echo "$FINAL" | jq .timestamp)

# Calculate energy consumed
JOULES_CONSUMED=$(echo "$J2 - $J1" | bc)
SECONDS_ELAPSED=$((T2 - T1))

# Convert to Watt-hours (1 Wh = 3600 joules)
WATT_HOURS=$(echo "scale=4; $JOULES_CONSUMED / 3600" | bc)

# Convert to kilowatt-hours (1 kWh = 3,600,000 joules)
KILOWATT_HOURS=$(echo "scale=6; $JOULES_CONSUMED / 3600000" | bc)

echo ""
echo "Measurement complete at $(date)"
echo "Duration: $SECONDS_ELAPSED seconds ($DURATION_MINUTES minutes)"
echo "Energy consumed:"
echo "  $JOULES_CONSUMED joules"
echo "  $WATT_HOURS Wh (Watt-hours)"
echo "  $KILOWATT_HOURS kWh (kilowatt-hours)"
echo ""
echo "Average power: $(echo "scale=2; $JOULES_CONSUMED / $SECONDS_ELAPSED" | bc) watts"
```

**Quick kWh reading (one-liner for 5-minute samples):**
```sh
J1=$(curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .total.joules_since_reset) && \
sleep 300 && \
J2=$(curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .total.joules_since_reset) && \
echo "scale=6; ($J2 - $J1) / 3600000" | bc
```

**Cost estimation (example at $0.12/kWh):**
```sh
RATE_PER_KWH=0.12  # Your electricity rate
KWH=$(curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq .total.joules_since_reset | xargs -I {} echo "scale=6; {} / 3600000" | bc)
COST=$(echo "scale=4; $KWH * $RATE_PER_KWH" | bc)
echo "Energy consumed since startup: $KWH kWh, Estimated cost: \$$COST"
```

**Per-component energy breakdown:**
```sh
# Get energy by component type (CPU, GPU, RAM, storage, accelerators)
curl -s http://localhost:8080/public/v1/warpt/power/metrics | jq -r '
  .components |
  to_entries[] |
  select(.value.watt_hours_since_reset > 0) |
  "\(.key): \(.value.watt_hours_since_reset | tostring) Wh"
'
```

Note: `watt_hours_since_reset` is now provided directly in the JSON response for all components and the total.

## systemd

```ini
[Unit]
Description=Power Daemon
After=network.target

[Service]
ExecStart=/usr/local/bin/power-daemon
Restart=on-failure
Environment=POWER_DAEMON_ADDR=0.0.0.0:8080
Environment=RUST_LOG=info
# Allow reading RAPL counters without root
SupplementaryGroups=powercap

[Install]
WantedBy=multi-user.target
```

## RAPL permissions (Linux)

```sh
sudo usermod -a -G powercap $USER   # then log out/in
# or for a service user:
sudo usermod -a -G powercap power-daemon
```

## Public deployment

To expose daemons and a fleet-wide aggregate dashboard publicly (via Cloudflare Tunnel, without revealing origin IPs):

| Component | Path | Purpose |
|-----------|------|---------|
| **Security** | [`deploy/SECURITY.md`](deploy/SECURITY.md) | **Required** — production checklist, hardening, incident response |
| **Cloudflare Tunnel** | [`deploy/CLOUDFLARE-TUNNEL.md`](deploy/CLOUDFLARE-TUNNEL.md) | How to get `TUNNEL_TOKEN` (dashboard, CLI, or API) |
| **Daemon edge** | [`deploy/daemon-edge/`](deploy/daemon-edge/) | Per-node nginx + Cloudflare Tunnel in front of host-run `power-daemon` |
| **Aggregator** | [`deploy/aggregator/`](deploy/aggregator/) | Polls tunneled nodes, stores history, serves dashboard and API |

Read **[deploy/SECURITY.md](deploy/SECURITY.md)** before any public deployment. See each component README for setup and host migration.

## Source layout

```
src/
├── main.rs         Startup, reader probing, measurement loop, HTTP server
├── reader.rs       PowerReader trait
├── rapl.rs         Intel/AMD RAPL (sysfs + MSR)
├── nvml.rs         NVIDIA NVML
├── amdgpu.rs       AMD GPU (sysfs)
├── intelgpu.rs     Intel iGPU estimate
├── tegra.rs        Jetson INA3221
├── cpufreq.rs      Raspberry Pi / generic ARM estimate
├── powermetrics.rs macOS
├── windows.rs      Windows power APIs
├── state.rs        Energy integration, shared state
├── handlers.rs     HTTP handlers
├── openapi.rs      OpenAPI spec + /help text
└── types.rs        API response types
```
