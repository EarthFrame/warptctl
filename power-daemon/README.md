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
GET /public/v1/warpt/power/metrics       Current power (W) and cumulative energy (J) in JSON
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
curl -s http://localhost:8080/public/v1/warpt/about | jq .measurement_sources
```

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
