//! Outbound fleet push to aggregator ingest API.

use crate::config::{PushPayload, WarptConfig};
use crate::handlers::SharedState;
use crate::types::MetricsResponse;
use reqwest::Client;
use serde_json::json;
use std::time::Duration;
use tracing::{info, warn};

#[derive(serde::Deserialize)]
struct FleetConfigResponse {
    push_interval_secs: u64,
    push_payload: String,
    min_push_interval_secs: u64,
}

#[derive(serde::Deserialize)]
pub struct JoinResponse {
    pub node_id: String,
    pub node_secret: String,
    pub push_interval_secs: u64,
    pub push_payload: String,
}

pub async fn join_fleet(
    aggregator_url: &str,
    enrollment_token: &str,
    node_id: Option<&str>,
    push_interval_secs: u64,
    push_payload: &str,
) -> Result<JoinResponse, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("{}/api/v1/fleet/join", aggregator_url.trim_end_matches('/'));
    let mut body = json!({
        "enrollment_token": enrollment_token,
        "push_interval_secs": push_interval_secs,
        "push_payload": push_payload,
    });
    if let Some(id) = node_id {
        body["node_id"] = json!(id);
    }
    let response = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("join failed: HTTP {}", response.status()));
    }
    response.json().await.map_err(|e| e.to_string())
}

pub fn spawn_fleet_push_loop(shared: SharedState, config: WarptConfig) {
    let aggregator = match config.fleet.aggregator_url.clone() {
        Some(u) if config.fleet.push_enabled => u,
        _ => return,
    };
    let node_id = match config.fleet.node_id.clone() {
        Some(id) => id,
        None => {
            warn!("fleet push enabled but node_id missing");
            return;
        }
    };
    let node_secret = match config.fleet.node_secret.clone() {
        Some(s) => s,
        None => {
            warn!("fleet push enabled but node_secret missing");
            return;
        }
    };

    tokio::spawn(async move {
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .expect("reqwest client");
        let mut interval_secs = config.fleet.push_interval_secs.max(5);
        let mut payload_mode = config.fleet.push_payload;

        loop {
            if config.fleet.allow_remote_policy {
                if let Ok(remote) =
                    fetch_fleet_config(&client, &aggregator, &node_id, &node_secret).await
                {
                    interval_secs = remote.push_interval_secs.max(remote.min_push_interval_secs);
                    payload_mode = match remote.push_payload.as_str() {
                        "full" => PushPayload::Full,
                        "window" => PushPayload::Window,
                        _ => PushPayload::Summary,
                    };
                }
            }

            match push_once(
                &client,
                &shared,
                &aggregator,
                &node_id,
                &node_secret,
                interval_secs,
                payload_mode,
            )
            .await
            {
                Ok(()) => {}
                Err(e) => warn!("fleet push failed: {}", e),
            }

            tokio::time::sleep(Duration::from_secs(interval_secs)).await;
        }
    });
}

async fn fetch_fleet_config(
    client: &Client,
    aggregator: &str,
    node_id: &str,
    secret: &str,
) -> Result<FleetConfigResponse, String> {
    let url = format!("{}/api/v1/fleet/config", aggregator.trim_end_matches('/'));
    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", secret))
        .header("X-Warpt-Node-Id", node_id)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("fleet config HTTP {}", response.status()));
    }
    response.json().await.map_err(|e| e.to_string())
}

async fn push_once(
    client: &Client,
    shared: &SharedState,
    aggregator: &str,
    node_id: &str,
    secret: &str,
    push_interval_secs: u64,
    payload: PushPayload,
) -> Result<(), String> {
    let metrics = {
        let state = shared.read().await;
        state.daemon.to_metrics(&state.source_statuses)
    };

    let body = build_ingest_body(&metrics, node_id, push_interval_secs, payload);
    let url = format!("{}/api/v1/ingest", aggregator.trim_end_matches('/'));
    let response = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", secret))
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if response.status().is_success() {
        info!("fleet push ok for {}", node_id);
        return Ok(());
    }
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("rate limited".into());
    }
    Err(format!("ingest HTTP {}", response.status()))
}

fn build_ingest_body(
    metrics: &MetricsResponse,
    node_id: &str,
    push_interval_secs: u64,
    payload: PushPayload,
) -> serde_json::Value {
    let mode = match payload {
        PushPayload::Summary => "summary",
        PushPayload::Full => "full",
        PushPayload::Window => "window",
    };
    match payload {
        PushPayload::Full => json!({
            "node_id": node_id,
            "timestamp": metrics.timestamp,
            "reset_time": metrics.reset_time,
            "push_interval_secs": push_interval_secs,
            "payload_mode": mode,
            "total": metrics.total,
            "components": metrics.components,
        }),
        _ => json!({
            "node_id": node_id,
            "timestamp": metrics.timestamp,
            "reset_time": metrics.reset_time,
            "push_interval_secs": push_interval_secs,
            "payload_mode": mode,
            "watts": metrics.total.watts,
            "joules_since_reset": metrics.total.joules_since_reset,
            "total": metrics.total,
        }),
    }
}

pub async fn run_join_from_env(config: &mut WarptConfig) -> Result<(), String> {
    let enrollment_token = match std::env::var("WARPT_ENROLLMENT_TOKEN") {
        Ok(t) if !t.is_empty() => t,
        _ => return Ok(()),
    };
    let aggregator = config
        .fleet
        .aggregator_url
        .clone()
        .or_else(|| std::env::var("WARPT_AGGREGATOR_URL").ok());
    let Some(aggregator) = aggregator else {
        return Ok(());
    };
    let payload = match config.fleet.push_payload {
        PushPayload::Full => "full",
        PushPayload::Window => "window",
        PushPayload::Summary => "summary",
    };
    match join_fleet(
        &aggregator,
        &enrollment_token,
        config.fleet.node_id.as_deref(),
        config.fleet.push_interval_secs,
        payload,
    )
    .await
    {
        Ok(resp) => {
            config.fleet.node_id = Some(resp.node_id);
            config.fleet.node_secret = Some(resp.node_secret);
            config.fleet.push_enabled = true;
            config.fleet.aggregator_url = Some(aggregator.clone());
            config.fleet.push_interval_secs = resp.push_interval_secs;
            let path = crate::config::config_path();
            if let Err(e) = crate::config::save_config(&path, config) {
                warn!("could not save config after join: {}", e);
            } else {
                info!(
                    "joined fleet as {}",
                    config.fleet.node_id.as_deref().unwrap_or("")
                );
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}
