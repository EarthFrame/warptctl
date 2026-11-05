# Cloud Deployment & Unified Aggregation Design

This document outlines the strategy for deploying `warpt-power-daemon` in cloud environments (AWS, GCP) and the design for a centralized aggregation dashboard for multi-node monitoring.

## 1. Cloud VM Deployment Guide (AWS/GCP)

Deploying power measurement in virtualized environments presents unique challenges because hardware access is often restricted by the hypervisor.

### 1.1 Hardware Access & Limitations
- **AWS (Bare Metal)**: On `.metal` instances (e.g., `c5.metal`, `p3dn.24xlarge`), `warpt-power-daemon` works exactly as it does on-prem. You have full access to RAPL counters and NVML.
- **AWS/GCP (Virtualized)**:
    - **CPU (RAPL)**: Most hypervisors do not pass through RAPL counters to guests. `warpt-power-daemon` will fall back to `ram_estimate` or report 0W if no other sources are found.
    - **GPU (NVML)**: If a GPU is attached via PCI pass-through (common in ML instances), `nvml` usually works perfectly and provides accurate power readings for the specific GPU assigned to the VM.
- **Recommendation**: For standard VMs without GPU, use the `POWER_DAEMON_TEST_MODE=true` for development, or rely on the `ram_estimate` fallback. We are investigating a "Cloud Metadata" reader that could pull power usage from CloudWatch/Stackdriver APIs if available.

### 1.2 Docker & Nextflow Integration
To measure power inside a container, the container needs access to the host's `warpt-power-daemon` API.

#### Docker Setup
Run the daemon on the host, then pass the host IP to the container:
```bash
# On the host
POWER_DAEMON_ADDR=0.0.0.0:8088 ./warpt-power-daemon

# In the container
docker run -e POWER_DAEMON_URL=http://172.17.0.1:8088 my-image powermeasure bwa mem ...
```

#### Nextflow Integration
Add the `powermeasure` wrapper directly to your process definitions:
```nextflow
process ALIGN {
    container 'my-bio-tools:latest'

    script:
    """
    powermeasure bwa mem ref.fa reads.fq > aligned.sam
    """
}
```

#### The "Per-Container" Challenge
Measuring the power of a *single* container on a shared host is technically challenging because hardware counters (RAPL, NVML) typically report at the level of the physical CPU package or GPU.

- **Current Approach**: `powermeasure` reports the **total node power** during the command's execution. This is accurate for dedicated VMs or when the container is the primary workload.
- **Future Research**: We are exploring **attribution models** that use cgroup-level resource usage (CPU cycles, memory bandwidth, GPU utilization) to proportionally attribute a slice of the total node power to a specific container. This would allow for multi-tenant energy accounting.

---

## 2. The `powermeasure` Wrapper

While the Python client already has a `wrap` command, we will promote it to a first-class standalone command `powermeasure`.

### 2.1 Functionality
- **Usage**: `powermeasure [options] -- <command> [args...]`
- **Output**: Reports total Joules, Watt-hours, duration, and average Watts to `stderr` or a JSON file.
- **Container Awareness**: Automatically looks for `POWER_DAEMON_URL` in the environment.

### 2.2 Implementation Plan
1.  Add a `powermeasure` entry point to the `client` package and native `warptctl` binary.
2.  Enhance the output to include a "per-process" summary that can be easily parsed by workflow managers like Nextflow to attach energy metrics to task metadata.

---

## 3. Unified Aggregation Dashboard (The "Power Grid")

Centralized collection and visualization for many machines across diverse platforms.

**Implemented (push-first):** [`aggregator/`](../aggregator/) — FastAPI service with **`POST /api/v1/fleet/join`**, **`POST /api/v1/ingest`**, dashboard, SQL rollups, and hybrid optional pull from `nodes.yaml`. Nodes run outbound push inside **warptctl** (`warptctl/src/fleet.rs`); config in `/etc/warpt/config.toml`. Operator flow: **[deploy/FLEET-ONBOARDING.md](../deploy/FLEET-ONBOARDING.md)**.

**Legacy (pull):** per-node public URLs via **[`deploy/daemon-edge/`](../deploy/daemon-edge/)** + Cloudflare; aggregator collector polls tunnel hostnames.

### 3.1 Architecture

- **Push (default):** Each node POSTs metrics on a configurable interval with Bearer `node_secret` after join. No inbound ports on compute nodes.
- **Pull (optional):** Aggregator polls each node's `/public/v1/warpt/power/metrics`. Requires reachable HTTPS URLs (typically tunnel + `ALLOWED_IPS`).
- **Security:** Per-node enrollment tokens for registration; per-node secrets for ingest; `AGGREGATOR_ADMIN_TOKEN` for admin; optional `AGGREGATOR_API_TOKEN` for read-only telemetry. Hostname masking via daemon config.

### 3.2 Data Storage & Metrics

The aggregator maintains real-time fleet totals, hourly/daily rollups in SQLite/PostgreSQL, audit events, and operational state. See [`aggregator/README.md`](../aggregator/README.md).

### 3.3 Aggregator API (implemented)

- `GET /api/v1/aggregate/now` — current total watts and per-node status
- `GET /api/v1/aggregate/history` — hourly/daily series
- `POST /api/v1/fleet/join` — register node with enrollment token (anti-hijack enforced)
- `POST /api/v1/ingest` — node push payload
- `GET /api/v1/fleet/config` — remote policy for daemon
- `GET/PATCH /api/v1/admin/*` — fleet defaults and per-node policy (Bearer admin token)
- `GET /api/v1/admin/audit` — query structured administrative audit log

Dashboard UI: EarthFrame-branded HTML at `/` with Nodes, Fleet settings, and legacy pull documentation tabs.

### 3.4 Multi-Platform Support
The Aggregator will seamlessly handle data from:
- **macOS**: via `powermetrics`
- **Linux**: via `rapl`/`nvml`
- **Windows**: via WinAPI
- **RPi**: via `cpufreq`
- **DGX**: via `nvml` (high-density GPU metrics)

---

## 4. Next Steps

1. **Nextflow / Docker docs** — standard `POWER_DAEMON_URL` patterns (see [FLEET-ONBOARDING.md](../deploy/FLEET-ONBOARDING.md)).
2. **Hardening** — node secret rotation, ingest rate limits, optional mTLS (see deploy plan Phase 4).
3. **Attribution models** — proportional container energy (see §1.2).
