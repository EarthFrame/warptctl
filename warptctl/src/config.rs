//! Node configuration: `/etc/warpt/config.toml` or `WARPT_CONFIG` path.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PushPayload {
    #[default]
    Summary,
    Full,
    Window,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonSection {
    #[serde(default = "default_addr")]
    pub addr: String,
    #[serde(default = "default_sample_ms")]
    pub sample_interval_ms: u64,
    #[serde(default)]
    pub mask_hostname: bool,
}

fn default_addr() -> String {
    "127.0.0.1:8088".into()
}

fn default_sample_ms() -> u64 {
    1000
}

impl Default for DaemonSection {
    fn default() -> Self {
        Self {
            addr: default_addr(),
            sample_interval_ms: default_sample_ms(),
            mask_hostname: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FleetSection {
    #[serde(default)]
    pub push_enabled: bool,
    pub aggregator_url: Option<String>,
    pub node_id: Option<String>,
    pub node_secret: Option<String>,
    #[serde(default = "default_push_secs")]
    pub push_interval_secs: u64,
    #[serde(default)]
    pub push_payload: PushPayload,
    #[serde(default = "default_true")]
    pub allow_remote_policy: bool,
}

fn default_push_secs() -> u64 {
    60
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WarptConfig {
    #[serde(default)]
    pub daemon: DaemonSection,
    #[serde(default)]
    pub fleet: FleetSection,
}

pub fn config_path() -> PathBuf {
    if let Ok(p) = std::env::var("WARPT_CONFIG") {
        return PathBuf::from(p);
    }
    if cfg!(target_os = "windows") {
        return PathBuf::from(r"C:\ProgramData\warpt\config.toml");
    }
    PathBuf::from("/etc/warpt/config.toml")
}

pub fn load_config() -> WarptConfig {
    let path = config_path();
    load_config_from_path(&path)
}

pub fn load_config_from_path(path: &Path) -> WarptConfig {
    if !path.exists() {
        return WarptConfig::default();
    }
    match fs::read_to_string(path) {
        Ok(contents) => toml::from_str(&contents).unwrap_or_default(),
        Err(_) => WarptConfig::default(),
    }
}

pub fn save_config(path: &Path, config: &WarptConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let contents = toml::to_string_pretty(config).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o640)
            .open(path)
            .map_err(|e| e.to_string())?;
        file.write_all(contents.as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::write(path, contents).map_err(|e| e.to_string())
    }
}

pub fn apply_env_overrides(mut config: WarptConfig) -> WarptConfig {
    if let Ok(v) = std::env::var("POWER_DAEMON_ADDR") {
        config.daemon.addr = v;
    }
    if let Ok(v) = std::env::var("POWER_DAEMON_INTERVAL_MS") {
        if let Ok(ms) = v.parse() {
            config.daemon.sample_interval_ms = ms;
        }
    }
    if let Ok(v) = std::env::var("WARPT_AGGREGATOR_URL") {
        config.fleet.aggregator_url = Some(v);
        config.fleet.push_enabled = true;
    }
    if let Ok(v) = std::env::var("WARPT_NODE_ID") {
        config.fleet.node_id = Some(v);
    }
    if let Ok(v) = std::env::var("WARPT_NODE_SECRET") {
        config.fleet.node_secret = Some(v);
    }
    if let Ok(v) = std::env::var("WARPT_PUSH_INTERVAL_SECS") {
        if let Ok(s) = v.parse() {
            config.fleet.push_interval_secs = s;
        }
    }
    config
}
