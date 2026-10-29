use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::AppHandle;
use tauri::Manager;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppMode {
    Local,
    Fleet,
}

impl Default for AppMode {
    fn default() -> Self {
        Self::Local
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub mode: AppMode,
    pub daemon_url: String,
    pub aggregator_url: String,
    pub aggregator_token: String,
    pub poll_interval_secs: u64,
    pub electricity_rate: f64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            mode: AppMode::Local,
            daemon_url: "http://127.0.0.1:8080".to_string(),
            aggregator_url: "http://127.0.0.1:9000".to_string(),
            aggregator_token: String::new(),
            poll_interval_secs: 2,
            electricity_rate: 0.12,
        }
    }
}

impl AppConfig {
    pub fn effective_poll_interval_secs(&self) -> u64 {
        match self.mode {
            AppMode::Local => self.poll_interval_secs.max(1),
            AppMode::Fleet => self.poll_interval_secs.max(30),
        }
    }

    pub fn docs_url(&self) -> String {
        match self.mode {
            AppMode::Local => format!(
                "{}/public/v1/warpt/power/docs",
                self.daemon_url.trim_end_matches('/')
            ),
            AppMode::Fleet => self.aggregator_url.trim_end_matches('/').to_string(),
        }
    }
}

pub fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .config_dir()
        .map_err(|e| e.to_string())?
        .join("warpt-tray");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    config_dir(app).map(|dir| dir.join("config.toml"))
}

pub fn load_config(app: &AppHandle) -> AppConfig {
    match config_path(app) {
        Ok(path) if path.exists() => match fs::read_to_string(&path) {
            Ok(contents) => toml::from_str(&contents).unwrap_or_default(),
            Err(_) => AppConfig::default(),
        },
        _ => AppConfig::default(),
    }
}

pub fn save_config(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    let path = config_path(app)?;
    let contents = toml::to_string_pretty(config).map_err(|e| e.to_string())?;
    fs::write(&path, contents).map_err(|e| e.to_string())
}
