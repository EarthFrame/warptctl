#![allow(dead_code)]
//! macOS power measurement via powermetrics.
//!
//! powermetrics requires root. We run it once per sample with a very short
//! sample window to get current power. The JSON output is parsed directly.

#[allow(dead_code)]
use crate::reader::{Error, PowerReader, PowerSample};
use std::process::Command;

#[allow(dead_code)]
pub struct PowermetricsReader;

impl PowermetricsReader {
    pub fn new() -> Result<Self, Error> {
        if !cfg!(target_os = "macos") {
            return Err(Error::NotAvailable("not macOS".into()));
        }
        // powermetrics must be in PATH and runnable (needs root in practice)
        match Command::new("which").arg("powermetrics").output() {
            Ok(out) if out.status.success() => {
                tracing::info!("powermetrics found");
                Ok(Self)
            }
            _ => Err(Error::NotAvailable("powermetrics not found".into())),
        }
    }
}

impl PowerReader for PowermetricsReader {
    fn name(&self) -> &str { "powermetrics" }
    fn description(&self) -> &str { "macOS powermetrics (Apple Silicon / Intel Mac)" }

    fn is_available(&self) -> bool {
        cfg!(target_os = "macos")
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        // Run powermetrics for one 100ms sample in JSON mode
        let output = Command::new("powermetrics")
            .args(["--samplers", "cpu_power,gpu_power", "-n", "1", "-i", "100", "-f", "json"])
            .output()
            .map_err(|e| Error::ReadFailed(e.to_string()))?;

        if !output.status.success() {
            return Err(Error::ReadFailed(
                "powermetrics failed (needs root?)".into()
            ));
        }

        // Parse the JSON output
        let text = String::from_utf8_lossy(&output.stdout);
        parse_powermetrics_json(&text)
    }
}

fn parse_powermetrics_json(json: &str) -> Result<Vec<PowerSample>, Error> {
    // powermetrics JSON has processor.package_watts and gpu.watts fields
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| Error::ReadFailed(format!("JSON parse: {}", e)))?;

    let mut samples = Vec::new();

    if let Some(cpu_watts) = value["processor"]["package_watts"].as_f64() {
        samples.push(PowerSample {
            id: 0,
            kind: "cpu".into(),
            model: "Apple CPU/SoC".into(),
            watts: cpu_watts,
        });
    }

    if let Some(gpu_watts) = value["gpu"]["watts"].as_f64() {
        samples.push(PowerSample {
            id: 0,
            kind: "gpu".into(),
            model: "Apple GPU".into(),
            watts: gpu_watts,
        });
    }

    if samples.is_empty() {
        return Err(Error::ReadFailed("no power fields in powermetrics output".into()));
    }

    Ok(samples)
}
