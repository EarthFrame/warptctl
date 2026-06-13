//! macOS power measurement via powermetrics.
//!
//! powermetrics requires root. We run it once per sample with a very short
//! sample window to get current power.
//!
//! Note: Some versions of powermetrics support JSON output via `-f json`,
//! but many (including those on newer macOS versions) only support `text`
//! and `plist`. To remain compatible across versions without adding
//! a plist dependency, we parse the standard text output.

use crate::reader::{Error, PowerReader, PowerSample};
use std::process::Command;

// Suppress dead code warnings on non-macOS platforms
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone)]
pub struct PowermetricsReader {
    use_sudo: bool,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl PowermetricsReader {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn new() -> Result<Self, Error> {
        if !cfg!(target_os = "macos") {
            return Err(Error::NotAvailable("not macOS".into()));
        }

        // Check if powermetrics is in PATH
        if !Command::new("which")
            .arg("powermetrics")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Err(Error::NotAvailable("powermetrics not found".into()));
        }

        // Probe if we can actually run it (requires root)
        // We run a very short sample with no output just to check permissions
        let output = Command::new("sudo")
            .args([
                "-n",
                "powermetrics",
                "-n",
                "1",
                "-i",
                "1",
                "--samplers",
                "cpu_power",
            ])
            .output();

        match output {
            Ok(out) if out.status.success() => {
                tracing::info!("powermetrics available (running as root via sudo)");
                Ok(Self { use_sudo: true })
            }
            _ => {
                // Try without sudo just in case, though it usually fails
                let output_no_sudo = Command::new("powermetrics")
                    .args(["-n", "1", "-i", "1", "--samplers", "cpu_power"])
                    .output();

                if let Ok(out) = output_no_sudo {
                    if out.status.success() {
                        tracing::info!("powermetrics available");
                        return Ok(Self { use_sudo: false });
                    }
                }

                Err(Error::NotAvailable(
                    "powermetrics failed (needs root/sudo?)".into(),
                ))
            }
        }
    }
}

impl PowerReader for PowermetricsReader {
    fn name(&self) -> &str {
        "powermetrics"
    }
    fn description(&self) -> &str {
        "macOS powermetrics (Apple Silicon / Intel Mac)"
    }

    fn is_available(&self) -> bool {
        cfg!(target_os = "macos")
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        // Use text format since JSON is not supported on all versions of powermetrics.
        // We run for a short 100ms interval to get instantaneous power.
        let mut cmd = if self.use_sudo {
            let mut c = Command::new("sudo");
            c.args(["-n", "powermetrics"]);
            c
        } else {
            Command::new("powermetrics")
        };

        let output = cmd
            .args(["--samplers", "cpu_power,gpu_power", "-n", "1", "-i", "100"])
            .output()
            .map_err(|e| Error::ReadFailed(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(Error::ReadFailed(format!(
                "powermetrics failed (exit code {}): {}",
                output.status.code().unwrap_or(-1),
                stderr.trim()
            )));
        }

        let text = String::from_utf8_lossy(&output.stdout);
        if text.trim().is_empty() {
            return Err(Error::ReadFailed("powermetrics produced no output".into()));
        }

        parse_powermetrics_text(&text)
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_powermetrics_text(text: &str) -> Result<Vec<PowerSample>, Error> {
    let mut samples = Vec::new();

    // Regex-like manual parsing for efficiency and to avoid extra dependencies.
    // We look for patterns like "CPU Power: 123 mW" or "GPU Power: 45 mW".

    for line in text.lines() {
        let line = line.trim();

        // 1. CPU Power
        if line.starts_with("CPU Power:") || line.starts_with("Processor Power:") {
            if let Some(watts) = extract_watts(line) {
                samples.push(PowerSample {
                    id: 0,
                    kind: "cpu".into(),
                    model: "Apple CPU".into(),
                    watts,
                });
            }
        }
        // 2. GPU Power
        else if line.starts_with("GPU Power:") {
            if let Some(watts) = extract_watts(line) {
                samples.push(PowerSample {
                    id: 0,
                    kind: "gpu".into(),
                    model: "Apple GPU".into(),
                    watts,
                });
            }
        }
        // 3. Combined/Package Power
        else if (line.starts_with("Combined Power") || line.starts_with("Package Power:"))
            && samples.is_empty()
        {
            if let Some(watts) = extract_watts(line) {
                samples.push(PowerSample {
                    id: 0,
                    kind: "soc".into(),
                    model: "Apple SoC Total".into(),
                    watts,
                });
            }
        }
    }

    if samples.is_empty() {
        return Err(Error::ReadFailed(format!(
            "could not find power metrics in output (first 200 chars): {:?}",
            &text[..text.len().min(200)]
        )));
    }

    Ok(samples)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn extract_watts(line: &str) -> Option<f64> {
    // Expected format: "Label: 123 mW" or "Label: 1.23 W"
    let parts: Vec<&str> = line.split(':').collect();
    if parts.len() < 2 {
        return None;
    }

    let val_part = parts[1].trim();
    let space_idx = val_part.find(' ')?;
    let num_str = &val_part[..space_idx];
    let unit_str = val_part[space_idx..].trim().to_lowercase();

    let num: f64 = num_str.parse().ok()?;

    if unit_str.starts_with("mw") {
        Some(num / 1000.0)
    } else if unit_str.starts_with('w') {
        Some(num)
    } else {
        None
    }
}
