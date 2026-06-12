//! AMD GPU power reader via sysfs (Linux).
//!
//! Reads power from amdgpu hwmon interface:
//!   /sys/class/drm/card*/device/hwmon/hwmon*/power1_average
//!
//! Works with discrete AMD GPUs (RX series, Radeon Pro, etc.)
//! and integrated AMD GPUs (Ryzen APUs).

use crate::reader::{Error, PowerReader, PowerSample};
use std::{fs, path::PathBuf};

#[derive(Clone)]
struct GpuDevice {
    id: u32,
    #[allow(dead_code)]
    card_path: PathBuf,
    #[allow(dead_code)]
    hwmon_path: PathBuf,
    power_path: PathBuf,
    model: String,
}

#[derive(Clone)]
pub struct AmdgpuReader {
    devices: Vec<GpuDevice>,
}

impl AmdgpuReader {
    pub fn new() -> Result<Self, Error> {
        let mut devices = Vec::new();

        // Enumerate all DRM cards
        let drm_base = std::path::Path::new("/sys/class/drm");
        if !drm_base.exists() {
            return Err(Error::NotAvailable("no /sys/class/drm".into()));
        }

        for entry in fs::read_dir(drm_base)
            .map_err(|e| Error::NotAvailable(e.to_string()))?
            .flatten()
        {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

            // Only look for cardN (not cardN-HDMI, etc.)
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }

            // Extract card number
            let card_num: u32 = name
                .trim_start_matches("card")
                .parse()
                .unwrap_or_else(|_| {
                    // Handle cases like "card0" -> 0
                    name.chars()
                        .skip(4)
                        .take_while(|c| c.is_ascii_digit())
                        .collect::<String>()
                        .parse()
                        .unwrap_or(0)
                });

            // Check if this is an AMD GPU by looking at vendor
            let vendor_path = path.join("device/vendor");
            if let Ok(vendor) = fs::read_to_string(&vendor_path) {
                let vendor = vendor.trim().to_lowercase();
                // AMD vendor ID is 0x1002
                if vendor != "0x1002" && !vendor.contains("1002") {
                    continue;
                }
            } else {
                // Can't determine vendor, skip
                continue;
            }

            // Find hwmon subdirectory
            let hwmon_base = path.join("device/hwmon");
            if !hwmon_base.exists() {
                continue;
            }

            // Look for power1_average in any hwmon subdirectory
            for hwmon_entry in fs::read_dir(&hwmon_base)
                .map_err(|e| Error::NotAvailable(e.to_string()))?
                .flatten()
            {
                let hwmon_path = hwmon_entry.path();
                let power_path = hwmon_path.join("power1_average");

                if power_path.exists() {
                    // Get model name if available
                    let model_path = path.join("device/product_name");
                    let model = fs::read_to_string(&model_path)
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|_| {
                            // Fallback to looking at revision or other identifiers
                            let revision_path = path.join("device/revision");
                            fs::read_to_string(&revision_path)
                                .map(|s| format!("AMD GPU (card{}) {}", card_num, s.trim()))
                                .unwrap_or_else(|_| format!("AMD GPU card{}", card_num))
                        });

                    devices.push(GpuDevice {
                        id: card_num,
                        card_path: path.clone(),
                        hwmon_path,
                        power_path,
                        model,
                    });
                    break; // Only take the first hwmon per card
                }
            }
        }

        if devices.is_empty() {
            return Err(Error::NotAvailable("no AMDGPU power sensors found".into()));
        }

        tracing::info!("AMDGPU: found {} device(s)", devices.len());
        Ok(Self { devices })
    }
}

fn read_power_mw(path: &PathBuf) -> Result<f64, Error> {
    // power1_average returns microwatts (10^-6 W)
    // Some kernels may return milliwatts or have different units
    let content = fs::read_to_string(path)
        .map_err(|e| Error::ReadFailed(format!("{}: {}", path.display(), e)))?;

    let value: f64 = content
        .trim()
        .parse()
        .map_err(|e| Error::ReadFailed(format!("parse {}: {}", path.display(), e)))?;

    // power1_average is in microwatts for amdgpu
    // Convert to watts
    if value == 0.0 {
        // Some cards return 0 when idle; check power1_input as fallback
        let input_path = path.parent().unwrap().join("power1_input");
        if input_path.exists() {
            if let Ok(content) = fs::read_to_string(&input_path) {
                if let Ok(val) = content.trim().parse::<f64>() {
                    return Ok(val / 1_000_000.0);
                }
            }
        }
    }

    Ok(value / 1_000_000.0)
}

impl PowerReader for AmdgpuReader {
    fn name(&self) -> &str {
        "amdgpu"
    }

    fn description(&self) -> &str {
        "AMD GPU power via sysfs hwmon"
    }

    fn is_available(&self) -> bool {
        !self.devices.is_empty()
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        let mut samples = Vec::new();

        for dev in &self.devices {
            match read_power_mw(&dev.power_path) {
                Ok(watts) => {
                    samples.push(PowerSample {
                        id: dev.id,
                        kind: "gpu".into(),
                        model: dev.model.clone(),
                        watts: watts.max(0.0),
                    });
                }
                Err(e) => {
                    tracing::warn!("Failed to read AMDGPU {}: {}", dev.id, e);
                    // Continue with other GPUs
                }
            }
        }

        if samples.is_empty() {
            return Err(Error::ReadFailed("no AMDGPU power readings available".into()));
        }

        Ok(samples)
    }
}
