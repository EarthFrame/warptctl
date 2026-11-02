use axum::{http::StatusCode, routing::get, Router};
use std::{sync::Arc, time::Duration};
use tokio::sync::RwLock;
use tower_http::{
    compression::CompressionLayer, cors::CorsLayer, timeout::TimeoutLayer, trace::TraceLayer,
};
use utoipa::OpenApi;
use utoipa_axum::{router::OpenApiRouter, routes};
use utoipa_swagger_ui::SwaggerUi;

use crate::config::{self, WarptConfig};
use crate::fleet;
use crate::handlers::{self, AppState, SharedState};
use crate::mock;
use crate::nvml;
use crate::openapi;
#[cfg(target_os = "macos")]
use crate::powermetrics;
use crate::ram;
#[cfg(all(target_os = "linux", any(target_arch = "x86", target_arch = "x86_64")))]
use crate::rapl;
use crate::reader::{self, PowerReader};
use crate::state::{DaemonState, SourceStatus};
use crate::types::SourceInfo;

#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
use crate::cpufreq;
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
use crate::tegra;

#[cfg(target_os = "linux")]
use crate::amdgpu;
#[cfg(target_os = "linux")]
use crate::intelgpu;
#[cfg(target_os = "windows")]
use crate::windows;

pub async fn run_daemon(addr_override: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    let mut warpt_config = config::apply_env_overrides(config::load_config());
    if let Err(e) = fleet::run_join_from_env(&mut warpt_config).await {
        tracing::warn!("{}", e);
    }

    let addr = addr_override
        .or_else(|| std::env::var("POWER_DAEMON_ADDR").ok())
        .unwrap_or_else(|| warpt_config.daemon.addr.clone());

    let interval_ms = warpt_config.daemon.sample_interval_ms;
    if std::env::var("POWER_DAEMON_MASK_HOSTNAME").is_err() && warpt_config.daemon.mask_hostname {
        std::env::set_var("POWER_DAEMON_MASK_HOSTNAME", "true");
    }

    let interval_ms = std::env::var("POWER_DAEMON_INTERVAL_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(interval_ms);

    let host_name = hostname();

    tracing::info!(
        "warptctl daemon v{} starting on {} ({}/{})",
        env!("CARGO_PKG_VERSION"),
        host_name,
        std::env::consts::OS,
        std::env::consts::ARCH
    );

    let readers = Arc::new(build_readers());

    if readers.is_empty() {
        tracing::error!("no active power sources — cannot start");
        std::process::exit(1);
    }

    let source_infos: Vec<SourceInfo> = readers
        .iter()
        .map(|r| SourceInfo {
            name: r.name().into(),
            description: r.description().into(),
            available: true,
        })
        .collect();

    let source_statuses: Vec<SourceStatus> = readers
        .iter()
        .map(|r| SourceStatus {
            name: r.name().into(),
            ok: true,
            last_error: None,
        })
        .collect();

    let shared = Arc::new(RwLock::new(AppState {
        daemon: DaemonState::new(host_name),
        source_statuses,
        source_infos,
    }));

    spawn_measurement_loop(shared.clone(), readers, interval_ms);
    fleet::spawn_fleet_push_loop(shared.clone(), warpt_config.clone());
    spawn_config_watcher(warpt_config.clone());

    let (router, api) = OpenApiRouter::with_openapi(openapi::ApiDoc::openapi())
        .nest(
            "/public/v1/warpt",
            OpenApiRouter::new()
                .routes(routes!(handlers::healthz))
                .nest(
                    "/power",
                    OpenApiRouter::new()
                        .routes(routes!(handlers::get_metrics))
                        .routes(routes!(handlers::get_prometheus_metrics))
                        .routes(routes!(handlers::get_about))
                        .route("/help", get(openapi::help)),
                ),
        )
        .split_for_parts();

    let app = Router::new()
        .merge(router)
        .merge(
            SwaggerUi::new("/public/v1/warpt/power/docs")
                .url("/public/v1/warpt/power/openapi.json", api),
        )
        .layer(TraceLayer::new_for_http())
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(30),
        ))
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .with_state(shared);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{}", addr);
    axum::serve(listener, app).await?;

    Ok(())
}

fn build_readers() -> Vec<Box<dyn PowerReader>> {
    let test_mode = std::env::var("POWER_DAEMON_TEST_MODE").is_ok();
    let mut active: Vec<Box<dyn PowerReader>> = Vec::new();
    let mut inactive: Vec<(&str, String)> = Vec::new();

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

    #[cfg(all(target_os = "linux", any(target_arch = "x86", target_arch = "x86_64")))]
    probe!("rapl", rapl::RaplReader::new());

    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
    {
        probe!("tegra", tegra::TegraReader::new());
        probe!("cpufreq", cpufreq::CpufreqReader::new());
    }

    #[cfg(target_os = "macos")]
    probe!("powermetrics", powermetrics::PowermetricsReader::new());

    probe!("nvml", Ok::<_, reader::Error>(nvml::NvmlReader::new()));

    #[cfg(target_os = "linux")]
    probe!("amdgpu", amdgpu::AmdgpuReader::new());

    #[cfg(target_os = "linux")]
    probe!("intelgpu", intelgpu::IntelGpuReader::new());

    #[cfg(target_os = "windows")]
    probe!("windows", windows::WindowsReader::new());

    probe!("ram_estimate", ram::RamReader::new());

    tracing::info!("power source inventory:");
    for r in &active {
        tracing::info!("  [active]      {} — {}", r.name(), r.description());
    }
    for (name, reason) in &inactive {
        tracing::info!("  [unavailable] {} — {}", name, reason);
    }

    active
}

fn spawn_measurement_loop(
    state: SharedState,
    readers: Arc<Vec<Box<dyn PowerReader>>>,
    interval_ms: u64,
) {
    tokio::spawn(async move {
        let interval = Duration::from_millis(interval_ms);
        loop {
            let readers_ref = readers.clone();
            let result = tokio::task::spawn_blocking(move || {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                    let mut s = Vec::with_capacity(readers_ref.len() * 2);
                    let mut st = Vec::with_capacity(readers_ref.len());
                    let mut err_count = 0;
                    for reader in readers_ref.iter() {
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
                                err_count += 1;
                                st.push(SourceStatus {
                                    name: reader.name().into(),
                                    ok: false,
                                    last_error: Some(e.to_string()),
                                });
                            }
                        }
                    }
                    (s, st, err_count)
                }))
            })
            .await;

            match result {
                Ok(Ok((all_samples, statuses, err_count))) => {
                    let mut s = state.write().await;
                    s.daemon.update(all_samples);
                    s.daemon.error_count += err_count;
                    s.source_statuses = statuses;
                }
                Ok(Err(_)) => {
                    tracing::error!("Measurement task panicked (caught)");
                    let mut s = state.write().await;
                    s.daemon.error_count += 1;
                }
                Err(e) => {
                    tracing::error!("Measurement task failed to spawn: {}", e);
                }
            }

            tokio::time::sleep(interval).await;
        }
    });
}

fn spawn_config_watcher(_initial_config: WarptConfig) {
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            if let Ok(mut sig) = signal(SignalKind::hangup()) {
                while sig.recv().await.is_some() {
                    tracing::info!("received SIGHUP, reloading configuration");
                    let reloaded = config::load_config();
                    tracing::info!(
                        "reloaded config: push_enabled={}",
                        reloaded.fleet.push_enabled
                    );
                }
            }
        }
    });
}

fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .or_else(|_| {
            std::process::Command::new("hostname")
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .map_err(std::io::Error::other)
        })
        .unwrap_or_else(|_| "unknown".to_string())
}
