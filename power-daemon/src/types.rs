//! API response types. These are what gets serialised as JSON.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// ms timestamp for interval tracking
pub fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Component {
    pub watts: f64,
    pub joules_since_reset: f64,
    pub watt_hours_since_reset: f64,
    pub reset_time: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<ComponentHealth>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHealth {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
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
pub struct MetricsResponse {
    pub hostname: String,
    pub timestamp: u64,
    pub reset_time: u64,
    pub components: Components,
    pub total: Total,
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
pub struct AboutResponse {
    pub daemon: DaemonInfo,
    pub measurement_sources: Vec<SourceInfo>,
    pub reset_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonInfo {
    pub name: String,
    pub version: String,
    pub hostname: String,
    pub uptime_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceInfo {
    pub name: String,
    pub description: String,
    pub available: bool,
}
