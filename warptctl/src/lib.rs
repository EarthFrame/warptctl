#![allow(clippy::uninlined_format_args, clippy::new_without_default)]

pub mod config;
pub mod cpufreq;
pub mod error;
pub mod fleet;
pub mod handlers;
pub mod mock;
pub mod nvml;
pub mod openapi;
pub mod powermetrics;
pub mod ram;
pub mod rapl;
pub mod reader;
pub mod state;
pub mod system;
pub mod tegra;
pub mod types;

#[cfg(target_os = "linux")]
pub mod amdgpu;
#[cfg(target_os = "linux")]
pub mod intelgpu;
#[cfg(target_os = "windows")]
pub mod windows;

pub mod client;
pub mod server;
