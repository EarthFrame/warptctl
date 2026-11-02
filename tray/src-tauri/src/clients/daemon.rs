use reqwest::Client;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DaemonError {
    #[error("request failed: {0}")]
    Request(String),
    #[error("invalid response: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHealth {
    pub status: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Component {
    pub watts: f64,
    pub joules_since_reset: f64,
    pub watt_hours_since_reset: f64,
    pub reset_time: u64,
    pub health: Option<ComponentHealth>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Accelerator {
    pub id: u32,
    pub r#type: String,
    pub model: String,
    pub watts: f64,
    pub joules_since_reset: f64,
    pub watt_hours_since_reset: f64,
    pub reset_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Components {
    pub cpu: Component,
    pub ram: Component,
    pub storage: Component,
    pub accelerators: Vec<Accelerator>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Total {
    pub watts: f64,
    pub joules_since_reset: f64,
    pub watt_hours_since_reset: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsResponse {
    pub hostname: Option<String>,
    pub timestamp: u64,
    pub reset_time: u64,
    pub error_count: u64,
    pub components: Components,
    pub total: Total,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonInfo {
    pub name: String,
    pub version: String,
    pub hostname: Option<String>,
    pub uptime_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceInfo {
    pub name: String,
    pub description: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AboutResponse {
    pub daemon: DaemonInfo,
    pub measurement_sources: Vec<SourceInfo>,
    pub reset_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
}

fn base_url(url: &str) -> String {
    url.trim_end_matches('/').to_string()
}

pub async fn fetch_health(client: &Client, base: &str) -> Result<HealthResponse, DaemonError> {
    let url = format!("{}/public/v1/warpt/healthz", base_url(base));
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| DaemonError::Request(e.to_string()))?;
    if !response.status().is_success() {
        return Err(DaemonError::Request(format!("HTTP {}", response.status())));
    }
    response
        .json()
        .await
        .map_err(|e| DaemonError::Parse(e.to_string()))
}

pub async fn fetch_metrics(client: &Client, base: &str) -> Result<MetricsResponse, DaemonError> {
    let url = format!("{}/public/v1/warpt/power/metrics", base_url(base));
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| DaemonError::Request(e.to_string()))?;
    if !response.status().is_success() {
        return Err(DaemonError::Request(format!("HTTP {}", response.status())));
    }
    response
        .json()
        .await
        .map_err(|e| DaemonError::Parse(e.to_string()))
}

pub async fn fetch_about(client: &Client, base: &str) -> Result<AboutResponse, DaemonError> {
    let url = format!("{}/public/v1/warpt/power/about", base_url(base));
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| DaemonError::Request(e.to_string()))?;
    if !response.status().is_success() {
        return Err(DaemonError::Request(format!("HTTP {}", response.status())));
    }
    response
        .json()
        .await
        .map_err(|e| DaemonError::Parse(e.to_string()))
}
