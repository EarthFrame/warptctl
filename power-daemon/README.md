# power-daemon

Minimal node-level power measurement daemon. Reads CPU, GPU, and accelerator
power from whatever sources are available on the host and exposes them over a
simple REST API.

## Platform support

| Platform          | CPU source   | GPU source |
|-------------------|--------------|------------|
| Linux x86 (Intel) | RAPL         | NVML       |
| Linux x86 (AMD)   | RAPL         | NVML       |
| Linux ARM (Jetson)| Tegra/INA3221| NVML       |
| Linux ARM (RPi)   | cpufreq est. | —          |
| macOS             | powermetrics | —          |

All sources that initialise successfully run simultaneously. On a machine with
both RAPL and an NVIDIA GPU you get readings from both.

## Build

```sh
make release              # CPU sources only
make release-nvidia       # + NVIDIA GPU support (requires CUDA toolkit)
```

Cross-compile for ARM:
```sh
cargo build --release --target aarch64-unknown-linux-gnu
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

## Endpoints

```
GET /health       Liveness check
GET /metrics      Current power (W) and cumulative energy (J)
GET /about        Daemon metadata and active measurement sources
GET /openapi.json OpenAPI 3.1 specification
GET /help         Human-readable API reference
```

## Quick start

```sh
# Current total node power
curl -s http://localhost:8080/metrics | jq .total.watts

# Average power over 60 seconds
J1=$(curl -s http://localhost:8080/metrics | jq .total.joules_since_reset)
T1=$(curl -s http://localhost:8080/metrics | jq .timestamp)
sleep 60
J2=$(curl -s http://localhost:8080/metrics | jq .total.joules_since_reset)
T2=$(curl -s http://localhost:8080/metrics | jq .timestamp)
echo "scale=1; ($J2 - $J1) / ($T2 - $T1)" | bc

# What sources are active on this node?
curl -s http://localhost:8080/about | jq .measurement_sources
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
├── rapl.rs         Intel/AMD RAPL
├── nvml.rs         NVIDIA NVML
├── tegra.rs        Jetson INA3221
├── cpufreq.rs      Raspberry Pi / generic ARM estimate
├── powermetrics.rs macOS
├── state.rs        Energy integration, shared state
├── handlers.rs     HTTP handlers
├── openapi.rs      OpenAPI spec + /help text
└── types.rs        API response types
```
