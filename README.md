# warpt-power-daemon

warpt-power-daemon is a node-level power measurement service. It collects readings from
hardware sources available on the host (RAPL, NVML, powermetrics, and others)
and exposes instantaneous power and cumulative energy through a REST API.

## Quick start

**Note**: before building from source, you'll need to install Rust and Cargo. For instructions, see [https://rust-lang.org/tools/install/](https://rust-lang.org/tools/install/).

Download a release binary from [GitHub Releases](https://github.com/EarthFrame/warpt-daemon/releases), or build from source:

```sh
make release
POWER_DAEMON_ADDR=127.0.0.1:8088 ./target/release/warpt-power-daemon
```

Verify the service:

```sh
curl -s http://127.0.0.1:8088/public/v1/warpt/healthz
curl -s http://127.0.0.1:8088/public/v1/warpt/power/metrics | jq .total.watts
```

OpenAPI documentation is served at `http://127.0.0.1:8088/public/v1/warpt/power/docs`.

## Installation

### Pre-built binaries

Release binaries are available on [GitHub Releases](https://github.com/EarthFrame/warpt-daemon/releases) for Linux (`x86_64`), macOS (`arm64`, `x86_64`), and Windows (`x86_64`).

Linux install:

```sh
curl -fsSL -o warpt-power-daemon \
  https://github.com/EarthFrame/warpt-daemon/releases/latest/download/warpt-power-daemon-linux-amd64
chmod +x warpt-power-daemon
sudo make install BINARY=$PWD/warpt-power-daemon
sudo make install-linux-service   # optional: systemd unit
```

Release binaries include NVIDIA NVML support and load the driver at runtime. On CPU-only hosts (no GPU or driver), NVML is skipped automatically — check startup logs for the power source inventory.

Maintainers publish releases by pushing a version tag (`v0.1.0`, etc.); see [`.github/workflows/README.md`](.github/workflows/README.md).

### Build from source

**Requirements:** Rust (stable). No CUDA toolkit is required — NVML is loaded from the host NVIDIA driver when present.

```sh
git clone https://github.com/EarthFrame/warpt-daemon.git
cd warpt-daemon
make install
sudo make install-linux-service   # optional: systemd unit
```

Other build targets:

```sh
make release              # release build with NVML (default)
make release-no-gpu       # release build without NVML
```

Cross-compilation examples:

```sh
cargo build --release --target x86_64-unknown-linux-musl
cargo build --release --target aarch64-apple-darwin
```

### systemd (Linux)

`make install-linux-service` creates a `warpt-power-daemon` system user in the `powercap` group (for RAPL), installs [`extras/warpt-power-daemon.service`](extras/warpt-power-daemon.service), and enables the service. Run `make install` first.

```sh
sudo make install-linux-service
make check-install
systemctl status warpt-power-daemon
```

To change settings, use `sudo systemctl edit warpt-power-daemon` and restart the service.

## Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `POWER_DAEMON_ADDR` | `127.0.0.1:8088` | Listen address |
| `POWER_DAEMON_INTERVAL_MS` | `1000` | Sampling interval in milliseconds |
| `POWER_DAEMON_MASK_HOSTNAME` | (unset) | When `true`, omit hostname from API responses |
| `POWER_DAEMON_TEST_MODE` | (unset) | When `true`, register a mock reader for testing |
| `RUST_LOG` | `info` | Log filter (see `tracing`) |

When using the [daemon edge proxy](deploy/daemon-edge/), bind to `127.0.0.1` and expose the service through the proxy.

## API

| Endpoint | Description |
|----------|-------------|
| `GET /public/v1/warpt/healthz` | Health check |
| `GET /public/v1/warpt/power/metrics` | Current power and cumulative energy (JSON) |
| `GET /public/v1/warpt/power/metrics/prometheus` | Prometheus exposition format |
| `GET /public/v1/warpt/power/about` | Version and active measurement sources |
| `GET /public/v1/warpt/power/openapi.json` | OpenAPI 3.1 specification |
| `GET /public/v1/warpt/power/docs` | Interactive API documentation (Swagger UI) |

The daemon reports current readings only; it does not retain historical samples. Energy over an interval is derived from the change in `total.joules_since_reset` between two requests. See the [Python client](python_client/README.md) for examples and workflow integration.

## Python client

The repository includes a dependency-free Python client and a `powermeasure` CLI for attributing energy to commands and batch jobs:

```sh
pip install -e python_client/
powermeasure -- ./your-command --args
```

See [python_client/README.md](python_client/README.md) for session management, Nextflow and SLURM integration, and API usage.

## Public deployment

Docker-based configurations under `deploy/` expose per-node APIs and a fleet aggregator through Cloudflare Tunnel, without publishing host IP addresses:

| Document | Description |
|----------|-------------|
| [deploy/SECURITY.md](deploy/SECURITY.md) | Security requirements for production deployment |
| [deploy/CLOUDFLARE-TUNNEL.md](deploy/CLOUDFLARE-TUNNEL.md) | Cloudflare Tunnel configuration |
| [deploy/daemon-edge/](deploy/daemon-edge/) | Per-node nginx and tunnel in front of the daemon |
| [deploy/aggregator/](deploy/aggregator/) | Fleet aggregation, dashboard, and public API |

## Platform support

| Platform | CPU | GPU / accelerators |
|----------|-----|-------------------|
| Linux x86 (Intel) | RAPL | NVML, Intel GPU (estimated) |
| Linux x86 (AMD) | RAPL | NVML, AMDGPU |
| Linux ARM (Jetson) | Tegra / INA3221 | NVML |
| Linux ARM (RPi) | cpufreq (estimated) | — |
| macOS | powermetrics | powermetrics |
| Windows | Windows APIs (estimated) | NVML |

All measurement sources that initialize successfully are sampled concurrently.

## Development

Install development dependencies and enable git hooks:

```sh
pip install -r requirements-dev.txt
pre-commit install
```

Run tests locally:

```sh
make fmt
make lint
make test
```

Continuous integration performs the same checks and produces cross-platform release binaries. See [CONTRIBUTING.md](CONTRIBUTING.md) and [`.github/workflows/README.md`](.github/workflows/README.md).

## Contributing

Please read [CONTRIBUTING.md](CONTRIBUTING.md) before submitting pull requests.

## License

This project is licensed under the MIT License. See [LICENSE](LICENSE) for the full text.
