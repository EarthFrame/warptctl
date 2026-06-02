//! HTTP endpoint handlers.

use crate::error::AppError;
use crate::state::{DaemonState, SourceStatus};
use crate::types::{AboutResponse, DaemonInfo, MetricsResponse, SourceInfo, now};
use axum::{extract::State, response::IntoResponse, Json};
use std::sync::Arc;
use tokio::sync::RwLock;

pub type SharedState = Arc<RwLock<AppState>>;

pub struct AppState {
    pub daemon: DaemonState,
    pub source_statuses: Vec<SourceStatus>,
    pub source_infos: Vec<SourceInfo>,
}

pub async fn healthz() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

pub async fn get_metrics(
    State(state): State<SharedState>,
) -> Result<Json<MetricsResponse>, AppError> {
    let s = state.read().await;
    Ok(Json(s.daemon.to_metrics(&s.source_statuses)))
}

pub async fn get_prometheus_metrics(State(state): State<SharedState>) -> impl IntoResponse {
    let s = state.read().await;
    s.daemon.to_prometheus()
}

pub async fn get_about(State(state): State<SharedState>) -> Result<Json<AboutResponse>, AppError> {
    let s = state.read().await;
    let uptime = now().saturating_sub(s.daemon.start_time);
    Ok(Json(AboutResponse {
        daemon: DaemonInfo {
            name: "power-daemon".into(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            hostname: s.daemon.hostname.clone(),
            uptime_seconds: uptime,
        },
        measurement_sources: s.source_infos.clone(),
        reset_time: s.daemon.reset_time,
    }))
}
