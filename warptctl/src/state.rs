//! Shared daemon state. Holds the latest power samples and cumulative energy totals.
//! Updated by the measurement loop, read by the HTTP handlers.

use crate::reader::PowerSample;
use crate::types::{
    now, now_millis, Accelerator, Component, ComponentHealth, Components, MetricsResponse, Total,
};
use std::collections::HashMap;

pub struct DaemonState {
    pub hostname: String,
    pub start_time: u64,
    pub reset_time: u64,
    pub error_count: u64,
    pub mask_hostname: bool,

    // Cumulative energy (joules) per component kind since last reset
    energy_joules: HashMap<String, f64>,

    // Per-accelerator cumulative energy keyed by (id, model)
    accel_energy_joules: HashMap<(u32, String), f64>,

    // Most recent readings
    last_samples: Vec<PowerSample>,
    last_sample_time: u64, // milliseconds since epoch (not seconds)
}

impl DaemonState {
    pub fn new(hostname: String) -> Self {
        let t = now();
        let mask_hostname = std::env::var("POWER_DAEMON_MASK_HOSTNAME")
            .map(|v| v.to_lowercase() == "true")
            .unwrap_or(false);

        Self {
            hostname,
            start_time: t,
            reset_time: t,
            error_count: 0,
            mask_hostname,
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
                match &*s.kind {
                    "cpu" | "ram" | "storage" | "soc" => {
                        *self.energy_joules.entry(s.kind.to_string()).or_insert(0.0) += joules;
                    }
                    "gpu" => {
                        if let Some(e) = self
                            .accel_energy_joules
                            .get_mut(&(s.id, s.model.to_string()))
                        {
                            *e += joules;
                        } else {
                            self.accel_energy_joules
                                .insert((s.id, s.model.to_string()), joules);
                        }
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

        let mut cpu_watts = 0.0;
        let mut gpu_watts = 0.0;
        for s in &self.last_samples {
            match &*s.kind {
                "cpu" | "soc" => cpu_watts += s.watts,
                "gpu" => gpu_watts += s.watts,
                _ => {}
            }
        }

        let cpu_joules = self.energy_joules.get("cpu").copied().unwrap_or(0.0)
            + self.energy_joules.get("soc").copied().unwrap_or(0.0);
        let ram_joules = self.energy_joules.get("ram").copied().unwrap_or(0.0);
        let storage_joules = self.energy_joules.get("storage").copied().unwrap_or(0.0);

        // Check for reader errors to set health status
        let cpu_health = readers
            .iter()
            .find(|r| {
                !r.ok
                    && matches!(
                        r.name.as_str(),
                        "rapl" | "tegra" | "cpufreq" | "powermetrics"
                    )
            })
            .map(|r| ComponentHealth {
                status: "error".into(),
                last_error: r.last_error.clone(),
            });

        let accelerators: Vec<Accelerator> = self
            .last_samples
            .iter()
            .filter(|s| &*s.kind == "gpu")
            .map(|s| {
                let joules = self
                    .accel_energy_joules
                    .get(&(s.id, s.model.to_string()))
                    .copied()
                    .unwrap_or(0.0);
                Accelerator {
                    id: s.id,
                    r#type: "gpu".into(),
                    model: s.model.to_string(),
                    watts: s.watts,
                    joules_since_reset: joules,
                    watt_hours_since_reset: joules / 3600.0,
                    reset_time: self.reset_time,
                }
            })
            .collect();

        let total_watts = cpu_watts + gpu_watts;
        let total_joules = cpu_joules
            + ram_joules
            + storage_joules
            + self.accel_energy_joules.values().sum::<f64>();

        MetricsResponse {
            hostname: if self.mask_hostname {
                None
            } else {
                Some(self.hostname.clone())
            },
            timestamp: t,
            reset_time: self.reset_time,
            error_count: self.error_count,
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
        use std::fmt::Write;
        let mut out = String::with_capacity(1024);

        out.push_str("# HELP node_power_watts Current instantaneous power draw in watts\n");
        out.push_str("# TYPE node_power_watts gauge\n");
        out.push_str(
            "# HELP node_energy_joules_total Cumulative energy consumed since reset in joules\n",
        );
        out.push_str("# TYPE node_energy_joules_total counter\n");
        out.push_str("# HELP node_energy_watt_hours_total Cumulative energy consumed since reset in watt-hours\n");
        out.push_str("# TYPE node_energy_watt_hours_total counter\n");

        let hostname = if self.mask_hostname {
            "masked"
        } else {
            &self.hostname
        };

        // Aggregate by kind
        let mut kind_watts = HashMap::new();
        for s in &self.last_samples {
            *kind_watts.entry(&*s.kind).or_insert(0.0) += s.watts;
        }

        for (kind, watts) in kind_watts {
            let joules = self.energy_joules.get(kind).copied().unwrap_or(0.0);
            let _ = writeln!(
                out,
                "node_power_watts{{hostname=\"{}\",kind=\"{}\"}} {}",
                hostname, kind, watts
            );
            let _ = writeln!(
                out,
                "node_energy_joules_total{{hostname=\"{}\",kind=\"{}\"}} {}",
                hostname, kind, joules
            );
            let _ = writeln!(
                out,
                "node_energy_watt_hours_total{{hostname=\"{}\",kind=\"{}\"}} {}",
                hostname,
                kind,
                joules / 3600.0
            );
        }

        // Individual accelerators
        for s in &self.last_samples {
            if &*s.kind == "gpu" {
                let joules = self
                    .accel_energy_joules
                    .get(&(s.id, s.model.to_string()))
                    .copied()
                    .unwrap_or(0.0);
                let _ = writeln!(
                    out,
                    "node_power_watts{{hostname=\"{}\",kind=\"gpu\",id=\"{}\",model=\"{}\"}} {}",
                    hostname, s.id, s.model, s.watts
                );
                let _ = writeln!(out, "node_energy_joules_total{{hostname=\"{}\",kind=\"gpu\",id=\"{}\",model=\"{}\"}} {}", hostname, s.id, s.model, joules);
                let _ = writeln!(out, "node_energy_watt_hours_total{{hostname=\"{}\",kind=\"gpu\",id=\"{}\",model=\"{}\"}} {}", hostname, s.id, s.model, joules / 3600.0);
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
