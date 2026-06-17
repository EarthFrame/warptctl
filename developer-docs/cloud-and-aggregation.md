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
POWER_DAEMON_ADDR=0.0.0.0:8080 ./warpt-power-daemon

# In the container
docker run -e POWER_DAEMON_URL=http://172.17.0.1:8080 my-image powermeasure bwa mem ...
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
1.  Add a `powermeasure` entry point to the `python_client` package.
2.  Enhance the output to include a "per-process" summary that can be easily parsed by workflow managers like Nextflow to attach energy metrics to task metadata.

---

## 3. Unified Aggregation Dashboard (The "Power Grid")

A centralized system to collect and visualize power data from 16+ machines across diverse platforms.

**Implemented:** see [`deploy/aggregator/`](../deploy/aggregator/) for the production aggregator service (FastAPI, file-based rollups, Cloudflare Tunnel edge). Per-node exposure uses [`deploy/daemon-edge/`](../deploy/daemon-edge/).

### 3.1 Architecture: The Aggregator Service
A separate Rust service (or a mode of the existing daemon) that acts as a collector.

- **Push vs. Pull**:
    - **Pull**: Aggregator polls each node's `/metrics` endpoint. Requires nodes to be reachable.
    - **Push**: Nodes periodically POST their metrics to the Aggregator. Better for nodes behind NAT or firewalls (e.g., Raspberry Pis at home).
- **Security & Privacy**:
    - **Anonymization**: Nodes are identified by a SHA-256 hash of their hostname or a unique `NODE_ID` environment variable. The Aggregator never stores or displays the raw hostname or IP.
    - **Authentication**: Nodes use a shared `AGGREGATOR_SECRET` to sign their payloads, preventing spoofing.
    - **TLS**: All communication is encrypted.

### 3.2 Data Storage & Metrics
The Aggregator will maintain:
- **Real-time**: Current aggregate wattage across the whole fleet.
- **Historical (24h)**: Time-series data stored in an in-memory buffer or a lightweight TSDB (e.g., SQLite with a WAL).
- **All-time**: A single "Total Energy Consumed" counter that persists across restarts.
- **Privacy-First API**: The dashboard API will only return aggregate numbers or anonymized node IDs (e.g., `node-8f2a`).

### 3.3 Aggregator API
A new set of endpoints for the dashboard:
- `GET /api/v1/aggregate/now`: Current total Watts and node count.
- `GET /api/v1/aggregate/history?window=24h`: Data points for graphing.
- `GET /api/v1/aggregate/total`: All-time Joules/kWh.
- `GET /api/v1/nodes`: List of active nodes (anonymized).

### 3.4 Multi-Platform Support
The Aggregator will seamlessly handle data from:
- **macOS**: via `powermetrics`
- **Linux**: via `rapl`/`nvml`
- **Windows**: via WinAPI
- **RPi**: via `cpufreq`
- **DGX**: via `nvml` (high-density GPU metrics)

---

## 4. Next Steps
1.  **Promote `powermeasure`**: Update `python_client` to install a `powermeasure` script.
2.  **Prototype Aggregator**: Create a new crate `power-aggregator` or add an `aggregator` module to the existing project.
3.  **Dashboard UI**: A simple React/Tailwind dashboard to visualize the aggregate data.
