use reqwest::header::{HeaderValue, AUTHORIZATION};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FleetError {
    #[error("request failed: {0}")]
    Request(String),
    #[error("invalid response: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetNode {
    pub id: String,
    pub reachable: bool,
    pub watts: Option<f64>,
    pub last_seen: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetNow {
    pub total_watts: f64,
    pub active_nodes: u32,
    pub total_nodes: u32,
    pub nodes: Vec<FleetNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetHealth {
    pub status: String,
    pub message: Option<String>,
}

fn base_url(url: &str) -> String {
    url.trim_end_matches('/').to_string()
}

fn authed_request(client: &Client, url: &str, token: &str) -> reqwest::RequestBuilder {
    let mut builder = client.get(url);
    if !token.is_empty() {
        if let Ok(value) = HeaderValue::from_str(&format!("Bearer {}", token)) {
            builder = builder.header(AUTHORIZATION, value);
        }
    }
    builder
}

pub async fn fetch_health(
    client: &Client,
    base: &str,
    token: &str,
) -> Result<FleetHealth, FleetError> {
    let url = format!("{}/api/v1/healthz", base_url(base));
    let response = authed_request(client, &url, token)
        .send()
        .await
        .map_err(|e| FleetError::Request(e.to_string()))?;
    if !response.status().is_success() {
        return Err(FleetError::Request(format!("HTTP {}", response.status())));
    }
    response
        .json()
        .await
        .map_err(|e| FleetError::Parse(e.to_string()))
}

pub async fn fetch_now(client: &Client, base: &str, token: &str) -> Result<FleetNow, FleetError> {
    let url = format!("{}/api/v1/aggregate/now", base_url(base));
    let response = authed_request(client, &url, token)
        .send()
        .await
        .map_err(|e| FleetError::Request(e.to_string()))?;
    if !response.status().is_success() {
        return Err(FleetError::Request(format!("HTTP {}", response.status())));
    }
    response
        .json()
        .await
        .map_err(|e| FleetError::Parse(e.to_string()))
}
