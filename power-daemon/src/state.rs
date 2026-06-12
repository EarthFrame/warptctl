//! Shared daemon state. Holds the latest power samples and cumulative energy totals.
//! Updated by the measurement loop, read by the HTTP handlers.

use crate::reader::PowerSample;
use crate::types::{
    Accelerator, Component, ComponentHealth, Components, MetricsResponse, Total, now, now_millis,
};
use std::collections::HashMap;

pub struct DaemonState {
    pub hostname: String,
    pub start_time: u64,
    pub reset_time: u64,

    // Cumulative energy (joules) per component kind since last reset
    energy_joules: HashMap<String, f64>,

    // Per-accelerator cumulative energy keyed by (id, type)
    accel_energy_joules: HashMap<(u32, String), f64>,

    // Most recent readings
    last_samples: Vec<PowerSample>,
    last_sample_time: u64, // milliseconds since epoch (not seconds)
}

impl DaemonState {
    pub fn new(hostname: String) -> Self {
        let t = now();
        Self {
            hostname,
            start_time: t,
            reset_time: t,
            energy_joules: HashMap::new(),
            accel_energy_joules: HashMap::new(),
            last_samples: Vec::new(),
            last_sample_time: now_millis(),
        }
    }

    /// Ingest a new batch of samples, integrating energy over the elapsed time.
    pub fn update(&mut self, samples: Vec<PowerSample>) {
        let t = now_millis();
        // Elapsed time in seconds (millisecond resolution), so joules = dt * watts.
        let dt = (t.saturating_sub(self.last_sample_time)) as f64 / 1000.0;

        if dt > 0.0 {
            for s in &samples {
                // Aggregate by component kind for cpu/ram/storage
                let joules = dt * s.watts;
                match s.kind.as_str() {
                    "cpu" | "ram" | "storage" | "soc" => {
                        *self.energy_joules.entry(s.kind.clone()).or_insert(0.0) += joules;
                    }
                    "gpu" => {
                        *self.accel_energy_joules
                            .entry((s.id, s.model.clone()))
                            .or_insert(0.0) += joules;
                    }
                    _ => {}
                }
            }
        }

        self.last_samples = samples;
        self.last_sample_time = t;
    }

    pub fn to_metrics(&self, readers: &[SourceStatus]) -> MetricsResponse {
        let t = now();

        let cpu_watts: f64 = self.last_samples.iter()
            .filter(|s| matches!(s.kind.as_str(), "cpu" | "soc"))
            .map(|s| s.watts)
            .sum();
        let gpu_watts: f64 = self.last_samples.iter()
            .filter(|s| s.kind == "gpu")
            .map(|s| s.watts)
            .sum();

        let cpu_joules = *self.energy_joules.get("cpu").unwrap_or(&0.0)
            + self.energy_joules.get("soc").unwrap_or(&0.0);
        let ram_joules = *self.energy_joules.get("ram").unwrap_or(&0.0);
        let storage_joules = *self.energy_joules.get("storage").unwrap_or(&0.0);

        // Check for reader errors to set health status
        let cpu_health = readers.iter()
            .find(|r| !r.ok && matches!(r.name.as_str(), "rapl" | "tegra" | "cpufreq" | "powermetrics"))
            .map(|r| ComponentHealth {
                status: "error".into(),
                last_error: r.last_error.clone(),
            });

        let accelerators: Vec<Accelerator> = self.last_samples.iter()
            .filter(|s| s.kind == "gpu")
            .map(|s| {
                let joules = *self.accel_energy_joules
                    .get(&(s.id, s.model.clone()))
                    .unwrap_or(&0.0);
                Accelerator {
                    id: s.id,
                    r#type: "gpu".into(),
                    model: s.model.clone(),
                    watts: s.watts,
                    joules_since_reset: joules,
                    watt_hours_since_reset: joules / 3600.0,
                    reset_time: self.reset_time,
                }
            })
            .collect();

        let total_watts = cpu_watts + gpu_watts;
        let total_joules = cpu_joules + ram_joules + storage_joules
            + self.accel_energy_joules.values().sum::<f64>();

        MetricsResponse {
            hostname: self.hostname.clone(),
            timestamp: t,
            reset_time: self.reset_time,
            components: Components {
                cpu: Component {
                    watts: cpu_watts,
                    joules_since_reset: cpu_joules,
                    watt_hours_since_reset: cpu_joules / 3600.0,
                    reset_time: self.reset_time,
                    health: cpu_health,
                },
                ram: Component {
                    watts: 0.0,
                    joules_since_reset: ram_joules,
                    watt_hours_since_reset: ram_joules / 3600.0,
                    reset_time: self.reset_time,
                    health: None,
                },
                storage: Component {
                    watts: 0.0,
                    joules_since_reset: storage_joules,
                    watt_hours_since_reset: storage_joules / 3600.0,
                    reset_time: self.reset_time,
                    health: None,
                },
                accelerators,
            },
            total: Total {
                watts: total_watts,
                joules_since_reset: total_joules,
                watt_hours_since_reset: total_joules / 3600.0,
            },
        }
    }

    pub fn to_prometheus(&self) -> String {
        let mut out = String::new();

        out.push_str("# HELP node_power_watts Current instantaneous power draw in watts\n");
        out.push_str("# TYPE node_power_watts gauge\n");

        out.push_str("# HELP node_energy_joules_total Cumulative energy consumed since reset in joules\n");
        out.push_str("# TYPE node_energy_joules_total counter\n");

        out.push_str("# HELP node_energy_watt_hours_total Cumulative energy consumed since reset in watt-hours\n");
        out.push_str("# TYPE node_energy_watt_hours_total counter\n");

        // Aggregate by kind
        let mut kind_watts = HashMap::new();
        for s in &self.last_samples {
            *kind_watts.entry(s.kind.clone()).or_insert(0.0) += s.watts;
        }

        for (kind, watts) in kind_watts {
            let joules = self.energy_joules.get(&kind).unwrap_or(&0.0);
            out.push_str(&format!(
                "node_power_watts{{hostname=\"{}\",kind=\"{}\"}} {}\n",
                self.hostname, kind, watts
            ));
            out.push_str(&format!(
                "node_energy_joules_total{{hostname=\"{}\",kind=\"{}\"}} {}\n",
                self.hostname, kind, joules
            ));
            out.push_str(&format!(
                "node_energy_watt_hours_total{{hostname=\"{}\",kind=\"{}\"}} {}\n",
                self.hostname, kind, joules / 3600.0
            ));
        }

        // Individual accelerators
        for s in &self.last_samples {
            if s.kind == "gpu" {
                let joules = self.accel_energy_joules.get(&(s.id, s.model.clone())).unwrap_or(&0.0);
                out.push_str(&format!(
                    "node_power_watts{{hostname=\"{}\",kind=\"gpu\",id=\"{}\",model=\"{}\"}} {}\n",
                    self.hostname, s.id, s.model, s.watts
                ));
                out.push_str(&format!(
                    "node_energy_joules_total{{hostname=\"{}\",kind=\"gpu\",id=\"{}\",model=\"{}\"}} {}\n",
                    self.hostname, s.id, s.model, joules
                ));
                out.push_str(&format!(
                    "node_energy_watt_hours_total{{hostname=\"{}\",kind=\"gpu\",id=\"{}\",model=\"{}\"}} {}\n",
                    self.hostname, s.id, s.model, joules / 3600.0
                ));
            }
        }

        out
    }
}

/// Tracks per-reader health for the /metrics health field
pub struct SourceStatus {
    pub name: String,
    pub ok: bool,
    pub last_error: Option<String>,
}
