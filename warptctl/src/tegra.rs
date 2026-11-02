#![allow(dead_code)]
//! NVIDIA Jetson Tegra power reader.
//!
//! Jetson boards expose power rails via INA3221 current sensors
//! accessible through the hwmon sysfs interface.
//! Tested on Jetson Nano, TX2, Xavier, Orin.

#[allow(dead_code)]
use crate::reader::{Error, PowerReader, PowerSample};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

#[allow(dead_code)]
#[derive(Clone)]
pub struct TegraReader {
    rails: Vec<Rail>,
}

#[derive(Clone)]
struct Rail {
    name: Arc<str>,
    kind: Arc<str>,
    model: Arc<str>,
    power_path: PathBuf, // in_powerN_input (milliwatts)
}

impl TegraReader {
    pub fn new() -> Result<Self, Error> {
        let mut rails = Vec::new();

        // Jetson boards expose INA3221 sensors under hwmon
        let hwmon_base = std::path::Path::new("/sys/class/hwmon");
        if !hwmon_base.exists() {
            return Err(Error::NotAvailable("no hwmon".into()));
        }

        for entry in fs::read_dir(hwmon_base)
            .map_err(|e| Error::NotAvailable(e.to_string()))?
            .flatten()
        {
            let hwmon_path = entry.path();
            let name_path = hwmon_path.join("name");

            // Look for INA3221 or Tegra-specific hwmon devices
            let dev_name = fs::read_to_string(&name_path).unwrap_or_default();
            let dev_name = dev_name.trim();

            if !dev_name.contains("ina3221") && !dev_name.contains("tegra") {
                continue;
            }

            // Each INA3221 has up to 3 channels: in_powerN_input
            for channel in 0..3 {
                let power_path = hwmon_path.join(format!("in_power{}_input", channel));
                let label_path = hwmon_path.join(format!("in_power{}_label", channel));

                if !power_path.exists() {
                    continue;
                }

                let label =
                    fs::read_to_string(&label_path).unwrap_or_else(|_| format!("rail-{}", channel));
                let label = label.trim().to_lowercase();

                // Map rail label to component kind
                let kind = if label.contains("cpu") {
                    "cpu"
                } else if label.contains("gpu") {
                    "gpu"
                } else if label.contains("soc") {
                    "soc"
                } else {
                    "other"
                };

                let label_arc: Arc<str> = label.into();
                rails.push(Rail {
                    name: label_arc.clone(),
                    kind: kind.into(),
                    model: format!("Tegra {}", label_arc).into(),
                    power_path,
                });
            }
        }

        if rails.is_empty() {
            return Err(Error::NotAvailable("no Tegra power rails found".into()));
        }

        tracing::info!("Tegra: found {} power rail(s)", rails.len());
        Ok(Self { rails })
    }
}

impl PowerReader for TegraReader {
    fn name(&self) -> &str {
        "tegra"
    }
    fn description(&self) -> &str {
        "NVIDIA Jetson Tegra power rails (INA3221)"
    }

    fn is_available(&self) -> bool {
        !self.rails.is_empty()
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        let mut samples = Vec::with_capacity(self.rails.len());

        for (idx, rail) in self.rails.iter().enumerate() {
            let content = fs::read_to_string(&rail.power_path)
                .map_err(|e| Error::ReadFailed(e.to_string()))?;
            let mw: f64 = content
                .trim()
                .parse()
                .map_err(|e| Error::ReadFailed(format!("parse: {}", e)))?;

            samples.push(PowerSample {
                id: idx as u32,
                kind: rail.kind.clone(),
                model: rail.model.clone(),
                watts: mw / 1000.0,
            });
        }

        Ok(samples)
    }
}
