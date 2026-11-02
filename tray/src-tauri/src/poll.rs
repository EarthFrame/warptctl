use crate::clients::daemon::{fetch_about, fetch_metrics};
use crate::clients::fleet::fetch_now;
use crate::config::{AppConfig, AppMode};
use crate::state::{format_tray_title, AppState, MetricsSnapshot};
use reqwest::Client;
use std::sync::Arc;
use std::time::Duration;
use tauri::tray::TrayIcon;
use tauri::{AppHandle, Emitter};
use tokio::sync::watch;
use tokio::time;

pub fn spawn_poll_loop(
    app: AppHandle,
    state: Arc<AppState>,
    mut config_rx: watch::Receiver<AppConfig>,
    tray: TrayIcon,
) {
    tauri::async_runtime::spawn(async move {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("failed to build HTTP client");

        let mut current_config = config_rx.borrow().clone();

        loop {
            let interval = current_config.effective_poll_interval_secs();
            let snapshot = match current_config.mode {
                AppMode::Local => poll_local(&client, &current_config).await,
                AppMode::Fleet => poll_fleet(&client, &current_config).await,
            };

            state.set_snapshot(snapshot.clone());
            update_tray(&tray, &snapshot);
            emit_snapshot(&app, &snapshot);

            let sleep = time::sleep(Duration::from_secs(interval));
            tokio::pin!(sleep);

            tokio::select! {
                _ = &mut sleep => {},
                changed = config_rx.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    current_config = config_rx.borrow().clone();
                }
            }
        }
    });
}

async fn poll_local(client: &Client, config: &AppConfig) -> MetricsSnapshot {
    match fetch_metrics(client, &config.daemon_url).await {
        Ok(metrics) => {
            let about = fetch_about(client, &config.daemon_url).await.ok();
            MetricsSnapshot::Local {
                metrics,
                about,
                electricity_rate: config.electricity_rate,
                stale: false,
            }
        }
        Err(err) => MetricsSnapshot::Error {
            message: err.to_string(),
            mode: AppMode::Local,
            stale: false,
        },
    }
}

async fn poll_fleet(client: &Client, config: &AppConfig) -> MetricsSnapshot {
    match fetch_now(client, &config.aggregator_url, &config.aggregator_token).await {
        Ok(metrics) => MetricsSnapshot::Fleet {
            metrics,
            stale: false,
        },
        Err(err) => MetricsSnapshot::Error {
            message: err.to_string(),
            mode: AppMode::Fleet,
            stale: false,
        },
    }
}

fn update_tray(tray: &TrayIcon, snapshot: &MetricsSnapshot) {
    let title = format_tray_title(Some(snapshot));
    let _ = tray.set_title(Some(&title));
}

fn emit_snapshot(app: &AppHandle, snapshot: &MetricsSnapshot) {
    match snapshot {
        MetricsSnapshot::Error { message, .. } => {
            let _ = app.emit("metrics-error", message.clone());
        }
        _ => {
            let _ = app.emit("metrics-updated", snapshot);
        }
    }
}
