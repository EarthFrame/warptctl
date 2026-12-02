# `warptctl` and `warpt-aggregator`

`warptctl` provides node-level power measurement (and, when measurement is not possible, decent estimates) without requiring metered PDUs or specialized data center hardware. It exposes instantaneous wattage, cumulative energy, and workload-level attribution through a REST API and CLI for _almost_ any computing platform.

---

## Node Agent (`warptctl`)

Compute nodes run a single, statically linked Rust binary (`warptctl`) with **zero runtime dependencies**.

### Installation

#### macOS (Homebrew)

```sh
brew tap EarthFrame/tap https://github.com/EarthFrame/homebrew-tap
brew trust earthframe/tap
brew install warptctl
brew services start warptctl
```

#### Ubuntu / Debian (APT)

Add the EarthFrame APT repository and install `warptctl`:

```sh
curl -fsSL https://apt.earthframe.com/earthframe.asc | sudo gpg --dearmor -o /usr/share/keyrings/earthframe-keyring.gpg
curl -fsSL https://apt.earthframe.com/earthframe.list | \
  sed 's#deb https://#deb [signed-by=/usr/share/keyrings/earthframe-keyring.gpg] https://#g' | \
  sudo tee /etc/apt/sources.list.d/earthframe.list > /dev/null
sudo apt-get update
sudo apt-get install -y warptctl
```

The `warptctl.service` systemd unit is enabled and started automatically.

For offline or air-gapped hosts, install directly from a release `.deb` artifact (`amd64` or `arm64`):

```sh
sudo apt install ./warptctl_<version>_<arch>.deb
```

#### Install Script (macOS / Linux)

```sh
curl -fsSL https://raw.githubusercontent.com/EarthFrame/warpt-daemon/main/scripts/install.sh | bash
```

Installs the pre-built static binary, creates `powermeasure` and `power-client` symlinks, and enables the background service.

#### Build from Source

```sh
make release
sudo make install
sudo make install-linux-service   # Linux systemd hosts only
```

---

### CLI Usage

#### Node Status & Active Readers

```sh
warptctl status
```

```text
Host:             framework-1
Power draw:       148.50 W
Energy consumed:  0.000509 kWh (1832.49 J)
Last reset:       2026-11-04 12:00:00 UTC (4h 38m ago)
Active sources:   amdgpu, ram_estimate
```

#### Command & Workflow Measurement (`powermeasure`)

Wrap any command, pipeline, or training run to emit a human-readable summary to `stderr` and structured JSON metrics to `stdout`:

```sh
warptctl measure -- python train.py
# Legacy alias (fully compatible):
powermeasure bwa mem ref.fa reads.fq > aligned.sam
```

```text
========================================
ENERGY REPORT
========================================
Command:    python train.py
Duration:   12.34 s
Avg Power:  148.50 W
Total:      1832.49 J
            0.5090 Wh
            0.000509 kWh
Est. Cost:  $0.0001 (at $0.12/kWh)
========================================
```

#### Containerized Workflows (Nextflow / Docker)

Mount the static `warptctl` binary directly into task containers without adding Python or runtime dependencies:

```groovy
process ALIGN {
    container 'quay.io/biocontainers/bwa:0.7.17'
    containerOptions '-v /usr/local/bin/warptctl:/bin/powermeasure:ro'

    script:
    """
    powermeasure bwa mem ref.fa reads.fq > aligned.sam
    """
}
```

#### Configuration

```sh
warptctl config show
sudo warptctl config set <key> <value>
```

---

## Desktop Tray App (`warpt-tray`)

A lightweight macOS / Linux menu bar application displaying real-time power draw and component breakdowns.

```sh
make tray-dev      # Run in development mode
make tray-release  # Build release bundle
```

---

## Repository Structure

```text
├── warptctl/          # Rust crate: daemon, measure CLI, fleet join, config
├── aggregator/        # Python FastAPI aggregator, persistence, web UI
├── client/            # Python measurement library & wrapper (powermeasure, power-client)
├── tray/              # Desktop Tauri tray application
├── design/            # EarthFrame brand design tokens, fonts, and assets
├── deploy/            # Systemd units, Homebrew formulas, and deployment guides
├── tests/             # End-to-end integration test suites
└── Makefile           # Top-level build and packaging targets
```

---

## Development & Testing

```sh
make test              # Run Rust unit tests
make aggregator-test   # Run Python aggregator test suite
make test-integration  # Run integration tests against a running daemon
make lint              # Check formatting and clippy lints
make deb-warptctl      # Build node agent .deb (dist/warptctl_*.deb)
make deb-aggregator    # Build aggregator .deb (dist/warpt-aggregator_*.deb)
make deb               # Build all .deb packages
make sbom              # Generate SPDX 2.3 & CycloneDX 1.5 SBOMs in dist/
```

---

## Security & Compliance (SBOM)

Generate standardized, machine-readable Software Bills of Materials under `dist/` for vulnerability scanning (Trivy, Grype, Snyk, Dependency-Track):

```sh
make sbom
```

- `dist/warptctl.cdx.json` / `dist/warptctl.spdx.json` — CycloneDX 1.5 and SPDX 2.3 manifests for `warptctl`
- `dist/warpt-full.cdx.json` / `dist/warpt-full.spdx.json` — CycloneDX 1.5 and SPDX 2.3 manifests for the full workspace

Pre-built SBOMs and `SHA256SUMS` checksums are published with every GitHub release.

---

License: [MIT](LICENSE) · EarthFrame Corporation
