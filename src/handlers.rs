//! HTTP endpoint handlers.

use crate::error::AppError;
use crate::state::{DaemonState, SourceStatus};
use crate::types::{now, AboutResponse, DaemonInfo, HealthResponse, MetricsResponse, SourceInfo};
use axum::{extract::State, response::IntoResponse, Json};
use std::sync::Arc;
use tokio::sync::RwLock;

pub type SharedState = Arc<RwLock<AppState>>;

pub struct AppState {
    pub daemon: DaemonState,
    pub source_statuses: Vec<SourceStatus>,
    pub source_infos: Vec<SourceInfo>,
}

#[utoipa::path(
    get,
    path = "/healthz",
    responses(
        (status = 200, description = "Daemon is healthy", body = HealthResponse)
    )
)]
pub async fn healthz() -> impl IntoResponse {
    Json(HealthResponse {
        status: "ok".into(),
    })
}

#[utoipa::path(
    get,
    path = "/metrics",
    responses(
        (status = 200, description = "Current power metrics", body = MetricsResponse)
    )
)]
pub async fn get_metrics(
    State(state): State<SharedState>,
) -> Result<Json<MetricsResponse>, AppError> {
    let s = state.read().await;
    Ok(Json(s.daemon.to_metrics(&s.source_statuses)))
}

#[utoipa::path(
    get,
    path = "/metrics/prometheus",
    responses(
        (status = 200, description = "Prometheus metrics", body = String)
    )
)]
pub async fn get_prometheus_metrics(State(state): State<SharedState>) -> impl IntoResponse {
    let s = state.read().await;
    s.daemon.to_prometheus()
}

#[utoipa::path(
    get,
    path = "/about",
    responses(
        (status = 200, description = "Daemon information", body = AboutResponse)
    )
)]
pub async fn get_about(State(state): State<SharedState>) -> Result<Json<AboutResponse>, AppError> {
    let s = state.read().await;
    let uptime = now().saturating_sub(s.daemon.start_time);
    Ok(Json(AboutResponse {
        daemon: DaemonInfo {
            name: "warpt-power-daemon".into(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            hostname: if s.daemon.mask_hostname {
                None
            } else {
                Some(s.daemon.hostname.clone())
            },
            uptime_seconds: uptime,
        },
        measurement_sources: s.source_infos.clone(),
        reset_time: s.daemon.reset_time,
    }))
}
