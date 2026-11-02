use crate::clients::daemon::{AboutResponse, MetricsResponse};
use crate::clients::fleet::FleetNow;
use crate::config::{AppConfig, AppMode};
use serde::Serialize;
use std::sync::Mutex;
use tokio::sync::watch;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum MetricsSnapshot {
    Local {
        metrics: MetricsResponse,
        about: Option<AboutResponse>,
        electricity_rate: f64,
        stale: bool,
    },
    Fleet {
        metrics: FleetNow,
        stale: bool,
    },
    Error {
        message: String,
        mode: AppMode,
        stale: bool,
    },
}

pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub snapshot: Mutex<Option<MetricsSnapshot>>,
    pub config_watch: watch::Sender<AppConfig>,
}

impl AppState {
    pub fn new(config: AppConfig) -> (Self, watch::Receiver<AppConfig>) {
        let (tx, rx) = watch::channel(config.clone());
        (
            Self {
                config: Mutex::new(config),
                snapshot: Mutex::new(None),
                config_watch: tx,
            },
            rx,
        )
    }

    pub fn update_config(&self, config: AppConfig) {
        if let Ok(mut current) = self.config.lock() {
            *current = config.clone();
        }
        let _ = self.config_watch.send(config);
    }

    pub fn get_config(&self) -> AppConfig {
        self.config.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn set_snapshot(&self, snapshot: MetricsSnapshot) {
        if let Ok(mut current) = self.snapshot.lock() {
            *current = Some(snapshot);
        }
    }

    pub fn get_snapshot(&self) -> Option<MetricsSnapshot> {
        self.snapshot.lock().ok().and_then(|s| s.clone())
    }
}

pub fn format_tray_title(snapshot: Option<&MetricsSnapshot>) -> String {
    match snapshot {
        Some(MetricsSnapshot::Local { metrics, stale, .. }) => {
            let label = format_watts(metrics.total.watts);
            if *stale {
                format!("{}*", label)
            } else {
                label
            }
        }
        Some(MetricsSnapshot::Fleet { metrics, stale }) => {
            let label = format_watts(metrics.total_watts);
            if *stale {
                format!("{}*", label)
            } else {
                label
            }
        }
        Some(MetricsSnapshot::Error { .. }) | None => "— W".to_string(),
    }
}

pub fn format_watts(watts: f64) -> String {
    if watts >= 1000.0 {
        format!("{:.1} kW", watts / 1000.0)
    } else if watts >= 100.0 {
        format!("{:.0} W", watts)
    } else {
        format!("{:.1} W", watts)
    }
}
