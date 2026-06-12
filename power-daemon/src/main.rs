//! Power daemon — measures node power and exposes it via a REST API.
//!
//! Every reader that can exist on this platform is probed at startup.
//! All that succeed are active simultaneously — e.g. RAPL + NVML on a
//! typical Linux workstation with an NVIDIA card.
//!
//! Platform support:
//!   Linux x86/x64  → RAPL (Intel/AMD CPU) + NVML (NVIDIA GPU) + AMDGPU + Intel GPU
//!   Linux ARM      → Tegra (Jetson) + cpufreq (RPi) + NVML (Jetson GPU)
//!   macOS          → powermetrics (Intel + Apple Silicon)
//!   Windows        → Windows power APIs + NVML (NVIDIA GPU)
//!
//! Configuration (env vars):
//!   POWER_DAEMON_ADDR         bind address          (default: 127.0.0.1:8080)
//!   POWER_DAEMON_INTERVAL_MS  sample interval ms    (default: 1000)
//!   RUST_LOG                  log level             (default: info)
//!   CPUFREQ_IDLE_WATTS        ARM idle power        (default: 1.0)
//!   CPUFREQ_DYNAMIC_WATTS     ARM dynamic power     (default: 2.5)
//!   INTEL_GPU_IDLE_WATTS      Intel iGPU idle       (default: 0.5)
//!   INTEL_GPU_DYNAMIC_WATTS   Intel iGPU dynamic    (default: 15.0)

mod cpufreq;
mod error;
mod handlers;
mod mock;
mod nvml;
mod powermetrics;
mod rapl;
mod reader;
mod state;
mod tegra;
mod types;
mod openapi;

#[cfg(target_os = "linux")]
mod amdgpu;
#[cfg(target_os = "linux")]
mod intelgpu;
#[cfg(target_os = "windows")]
mod windows;

use axum::{routing::get, Router};
use handlers::{AppState, SharedState};
use reader::PowerReader;
use state::{DaemonState, SourceStatus};
use std::{sync::Arc, time::Duration};
use tokio::sync::RwLock;
use tower_http::{
    compression::CompressionLayer,
    cors::CorsLayer,
    timeout::TimeoutLayer,
    trace::TraceLayer,
};
use types::SourceInfo;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_env("RUST_LOG")
                .add_directive("info".parse().unwrap()),
        )
        .init();

    let addr = std::env::var("POWER_DAEMON_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into());
    let interval_ms: u64 = std::env::var("POWER_DAEMON_INTERVAL_MS")
        .ok().and_then(|v| v.parse().ok()).unwrap_or(1000);

    let hostname = hostname();

    tracing::info!("power-daemon v{} starting on {} ({}/{})",
        env!("CARGO_PKG_VERSION"), hostname,
        std::env::consts::OS, std::env::consts::ARCH);

    let readers = build_readers();

    if readers.is_empty() {
        tracing::error!("no active power sources — cannot start");
        std::process::exit(1);
    }

    let source_infos: Vec<SourceInfo> = readers.iter().map(|r| SourceInfo {
        name: r.name().into(),
        description: r.description().into(),
        available: true,
    }).collect();

    let source_statuses: Vec<SourceStatus> = readers.iter().map(|r| SourceStatus {
        name: r.name().into(),
        ok: true,
        last_error: None,
    }).collect();

    let shared = Arc::new(RwLock::new(AppState {
        daemon: DaemonState::new(hostname),
        source_statuses,
        source_infos,
    }));

    spawn_measurement_loop(shared.clone(), readers, interval_ms);

    let power_api = Router::new()
        .route("/metrics", get(handlers::get_metrics))
        .route("/metrics/prometheus", get(handlers::get_prometheus_metrics))
        .route("/about", get(handlers::get_about))
        .route("/openapi.json", get(openapi::openapi))
        .route("/help", get(openapi::help));

    let warpt_api = Router::new()
        .route("/healthz", get(handlers::healthz))
        .nest("/power", power_api);

    let app = Router::new()
        .nest("/public/v1/warpt", warpt_api)
        .layer(TraceLayer::new_for_http())
        .layer(TimeoutLayer::new(Duration::from_secs(30)))
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .with_state(shared);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{}", addr);
    axum::serve(listener, app).await?;

    Ok(())
}

/// Probe every reader that could exist on this platform.
///
/// Every candidate is tried independently and all that succeed are kept.
/// A machine with both RAPL and NVML will have both active. A Jetson Nano
/// running Tegra + NVML will have both active. A Raspberry Pi that fails
/// Tegra will still succeed cpufreq.
///
/// A clear inventory is logged at INFO level so operators immediately know
/// what is and isn't being measured.
fn build_readers() -> Vec<Box<dyn PowerReader>> {
    // Check for test mode - adds a mock reader for API testing
    let test_mode = std::env::var("POWER_DAEMON_TEST_MODE").is_ok();

    // Probe all candidates for this platform. #[cfg] gates compilation so
    // we only attempt readers that can physically exist on this OS/arch.
    let mut active: Vec<Box<dyn PowerReader>> = Vec::new();
    let mut inactive: Vec<(&str, String)> = Vec::new();

    // Add mock reader in test mode
    if test_mode {
        active.push(Box::new(mock::MockReader::new()));
    }

    macro_rules! probe {
        ($label:expr, $expr:expr) => {{
            match $expr {
                Ok(r) => {
                    let r: Box<dyn PowerReader> = Box::new(r);
                    if r.is_available() {
                        active.push(r);
                    } else {
                        inactive.push(($label, "initialised but reports unavailable".into()));
                    }
                }
                Err(e) => {
                    inactive.push(($label, e.to_string()));
                }
            }
        }};
    }

    // ── Linux x86/x64 ─────────────────────────────────────────────────────
    #[cfg(all(target_os = "linux", any(target_arch = "x86", target_arch = "x86_64")))]
    probe!("rapl", rapl::RaplReader::new());

    // ── Linux ARM ─────────────────────────────────────────────────────────
    // Both Tegra and cpufreq are probed independently:
    //   Jetson:        Tegra succeeds (direct rails), cpufreq may also succeed
    //   Raspberry Pi:  Tegra fails,                  cpufreq succeeds
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
    {
        probe!("tegra",   tegra::TegraReader::new());
        probe!("cpufreq", cpufreq::CpufreqReader::new());
    }

    // ── macOS ─────────────────────────────────────────────────────────────
    #[cfg(target_os = "macos")]
    probe!("powermetrics", powermetrics::PowermetricsReader::new());

    // ── NVIDIA GPUs (any platform, opt-in feature) ────────────────────────
    probe!("nvml", Ok::<_, reader::Error>(nvml::NvmlReader::new()));

    // ── AMD GPUs (Linux only, sysfs interface) ─────────────────────────────
    #[cfg(target_os = "linux")]
    probe!("amdgpu", amdgpu::AmdgpuReader::new());

    // ── Intel iGPUs (Linux only, frequency-based estimation) ────────────────
    #[cfg(target_os = "linux")]
    probe!("intelgpu", intelgpu::IntelGpuReader::new());

    // ── Windows power monitoring ────────────────────────────────────────────
    #[cfg(target_os = "windows")]
    probe!("windows", windows::WindowsReader::new());

    // Startup inventory — logged at INFO so it's always visible
    tracing::info!("power source inventory:");
    for r in &active {
        tracing::info!("  [active]      {} — {}", r.name(), r.description());
    }
    for (name, reason) in &inactive {
        tracing::info!("  [unavailable] {} — {}", name, reason);
    }

    active
}

/// Poll all active readers every interval, collecting all samples from all
/// sources. Updates state with the merged sample set and per-reader health.
fn spawn_measurement_loop(
    state: SharedState,
    readers: Vec<Box<dyn PowerReader>>,
    interval_ms: u64,
) {
    tokio::spawn(async move {
        let interval = Duration::from_millis(interval_ms);
        loop {
            tokio::time::sleep(interval).await;

            // Perform all hardware reads in a blocking thread to avoid stalling the async runtime.
            // This prevents "lag" in the HTTP API when hardware reads (like powermetrics) take time.
            let readers_clone = readers.clone();
            let (all_samples, statuses) = tokio::task::spawn_blocking(move || {
                let mut s = Vec::new();
                let mut st = Vec::new();
                for reader in &readers_clone {
                    match reader.read() {
                        Ok(samples) => {
                            s.extend(samples);
                            st.push(SourceStatus {
                                name: reader.name().into(),
                                ok: true,
                                last_error: None,
                            });
                        }
                        Err(e) => {
                            st.push(SourceStatus {
                                name: reader.name().into(),
                                ok: false,
                                last_error: Some(e.to_string()),
                            });
                        }
                    }
                }
                (s, st)
            }).await.unwrap_or_else(|e| {
                tracing::error!("Measurement task panicked: {}", e);
                (Vec::new(), Vec::new())
            });

            let mut s = state.write().await;
            s.daemon.update(all_samples);
            s.source_statuses = statuses;
        }
    });
}

fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .or_else(|_| {
            std::process::Command::new("hostname")
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))
        })
        .unwrap_or_else(|_| "unknown".into())
        .trim()
        .to_string()
}
