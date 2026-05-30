//! Power daemon — measures node power and exposes it via a REST API.
//!
//! Every reader that can exist on this platform is probed at startup.
//! All that succeed are active simultaneously — e.g. RAPL + NVML on a
//! typical Linux workstation with an NVIDIA card.
//!
//! Platform support:
//!   Linux x86/x64  → RAPL (Intel/AMD) + NVML (NVIDIA GPU)
//!   Linux ARM       → Tegra (Jetson) + cpufreq (RPi) + NVML (Jetson GPU)
//!   macOS           → powermetrics (Intel + Apple Silicon)
//!
//! Configuration (env vars):
//!   POWER_DAEMON_ADDR         bind address          (default: 127.0.0.1:8080)
//!   POWER_DAEMON_INTERVAL_MS  sample interval ms    (default: 1000)
//!   RUST_LOG                  log level             (default: info)

mod cpufreq;
mod handlers;
mod nvml;
mod powermetrics;
mod rapl;
mod reader;
mod state;
mod tegra;
mod types;
mod openapi;

use axum::{routing::get, Router};
use handlers::{AppState, SharedState};
use reader::PowerReader;
use state::{DaemonState, SourceStatus};
use std::{sync::Arc, time::Duration};
use tokio::sync::RwLock;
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

    let app = Router::new()
        .route("/health",  get(handlers::health))
        .route("/metrics", get(handlers::get_metrics))
        .route("/about",       get(handlers::get_about))
        .route("/openapi.json", get(openapi::openapi))
        .route("/help",        get(openapi::help))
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
    // Probe all candidates for this platform. #[cfg] gates compilation so
    // we only attempt readers that can physically exist on this OS/arch.
    let mut active: Vec<Box<dyn PowerReader>> = Vec::new();
    let mut inactive: Vec<(&str, String)> = Vec::new();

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

            let mut all_samples = Vec::new();
            let mut statuses    = Vec::new();

            for reader in &readers {
                match reader.read() {
                    Ok(samples) => {
                        tracing::debug!("{}: {} sample(s)", reader.name(), samples.len());
                        all_samples.extend(samples);
                        statuses.push(SourceStatus {
                            name: reader.name().into(),
                            ok: true,
                            last_error: None,
                        });
                    }
                    Err(e) => {
                        tracing::warn!("{} read error: {}", reader.name(), e);
                        statuses.push(SourceStatus {
                            name: reader.name().into(),
                            ok: false,
                            last_error: Some(e.to_string()),
                        });
                    }
                }
            }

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
