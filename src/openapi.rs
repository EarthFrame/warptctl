//! OpenAPI auto-generation via utoipa.

use crate::types;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    paths(),
    components(
        schemas(
            types::Component,
            types::ComponentHealth,
            types::Accelerator,
            types::MetricsResponse,
            types::Components,
            types::Total,
            types::AboutResponse,
            types::DaemonInfo,
            types::SourceInfo,
            types::HealthResponse,
        )
    ),
    tags(
        (name = "power", description = "Power measurement endpoints")
    )
)]
pub struct ApiDoc;

/// GET /help — plain-text human-readable API reference
pub async fn help() -> Response {
    let text = format!(
        r#"warpt-power-daemon {version}

ENDPOINTS
─────────────────────────────────────────────────────────────────────────────

GET /public/v1/warpt/healthz
  Liveness check. Returns 200 {{"status":"ok"}} when the daemon is running.
  Use for load-balancer probes.

GET /public/v1/warpt/power/metrics
  Current power snapshot (JSON). Returns watts (instantaneous),
  joules_since_reset (cumulative), and watt_hours_since_reset (cumulative)
  for cpu, ram, storage, and each accelerator, plus a total.

GET /public/v1/warpt/power/metrics/prometheus
  Current power snapshot in Prometheus exposition format.

  To compute average power over a window:
    t1 = GET /public/v1/warpt/power/metrics  →  save total.joules_since_reset and timestamp
    t2 = GET /public/v1/warpt/power/metrics  →  save total.joules_since_reset and timestamp
    avg_watts = (t2.joules - t1.joules) / (t2.timestamp - t1.timestamp)

  If reset_time differs between snapshots a counter reset occurred; discard
  that window or handle the gap explicitly.

GET /public/v1/warpt/power/about
  Daemon version, hostname, uptime, and the list of power sources that were
  found and activated at startup (e.g. rapl, nvml, tegra, cpufreq).

GET /public/v1/warpt/power/openapi.json
  OpenAPI 3.1 specification for this API (machine-readable).

GET /public/v1/warpt/power/help
  This page.

GET /public/v1/warpt/power/docs
  Swagger UI interactive documentation.

POWER SOURCES
─────────────────────────────────────────────────────────────────────────────

  rapl          Intel/AMD CPU power via RAPL energy counters (Linux x86)
  nvml          NVIDIA GPU power via NVML (inactive without NVIDIA driver/GPU)
  tegra         Jetson CPU/SoC/GPU power via INA3221 hwmon (Linux ARM)
  cpufreq       Estimated CPU power from frequency (Raspberry Pi / generic ARM)
  powermetrics  CPU + integrated GPU power via powermetrics (macOS)

  All sources that initialise successfully are active simultaneously.
  Run GET /about to see which are active on this node.

NOTES
─────────────────────────────────────────────────────────────────────────────

  All timestamps are Unix epoch seconds (UTC).
  Energy is in joules; power is in watts.
  RAPL accuracy: ±15–20%.  NVML accuracy: ±2–5%.  cpufreq: estimate only.

  Full spec:  GET /openapi.json
"#,
        version = env!("CARGO_PKG_VERSION")
    );

    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        text,
    )
        .into_response()
}
