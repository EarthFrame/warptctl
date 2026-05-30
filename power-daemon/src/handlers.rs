//! HTTP endpoint handlers.

use crate::state::{DaemonState, SourceStatus};
use crate::types::{AboutResponse, DaemonInfo, MetricsResponse, SourceInfo, now};
use axum::{extract::State, Json};
use std::sync::Arc;
use tokio::sync::RwLock;

pub type SharedState = Arc<RwLock<AppState>>;

pub struct AppState {
    pub daemon: DaemonState,
    pub source_statuses: Vec<SourceStatus>,
    pub source_infos: Vec<SourceInfo>,
}

pub async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

pub async fn get_metrics(State(state): State<SharedState>) -> Json<MetricsResponse> {
    let s = state.read().await;
    Json(s.daemon.to_metrics(&s.source_statuses))
}

pub async fn get_about(State(state): State<SharedState>) -> Json<AboutResponse> {
    let s = state.read().await;
    let uptime = now().saturating_sub(s.daemon.start_time);
    Json(AboutResponse {
        daemon: DaemonInfo {
            name: "power-daemon".into(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            hostname: s.daemon.hostname.clone(),
            uptime_seconds: uptime,
        },
        measurement_sources: s.source_infos.clone(),
        reset_time: s.daemon.reset_time,
    })
}
