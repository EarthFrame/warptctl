#![allow(dead_code)]
//! CPU frequency-based power estimation for ARM boards (Raspberry Pi, etc.)
//!
//! There is no direct power measurement hardware on most Raspberry Pi boards.
//! We estimate CPU power from the current frequency as:
//!   P = P_idle + (freq / freq_max) * P_dynamic
//!
//! Default constants are tuned for Raspberry Pi 4. Override via env:
//!   CPUFREQ_IDLE_WATTS, CPUFREQ_DYNAMIC_WATTS

#[allow(dead_code)]
use crate::reader::{Error, PowerReader, PowerSample};
use std::fs;
use std::sync::Arc;

#[allow(dead_code)]
#[derive(Clone)]
pub struct CpufreqReader {
    idle_watts: f64,
    dynamic_watts: f64,
    freq_max_khz: u64,
    freq_paths: Vec<String>,
    kind: Arc<str>,
    model: Arc<str>,
}

impl CpufreqReader {
    pub fn new() -> Result<Self, Error> {
        let base = "/sys/devices/system/cpu/cpu0/cpufreq";
        if !std::path::Path::new(base).exists() {
            return Err(Error::NotAvailable("cpufreq sysfs not found".into()));
        }

        let freq_max_khz = fs::read_to_string(format!("{}/cpuinfo_max_freq", base))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(2_000_000);

        let idle_watts = std::env::var("CPUFREQ_IDLE_WATTS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0);
        let dynamic_watts = std::env::var("CPUFREQ_DYNAMIC_WATTS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2.5);

        let mut freq_paths = Vec::new();
        for cpu in 0..crate::system::logical_cpu_count() {
            freq_paths.push(format!(
                "/sys/devices/system/cpu/cpu{}/cpufreq/scaling_cur_freq",
                cpu
            ));
        }

        tracing::info!(
            "cpufreq: max {}MHz, idle={:.1}W, dynamic={:.1}W",
            freq_max_khz / 1000,
            idle_watts,
            dynamic_watts
        );
        Ok(Self {
            idle_watts,
            dynamic_watts,
            freq_max_khz,
            freq_paths,
            kind: "cpu".into(),
            model: "ARM CPU (estimated)".into(),
        })
    }

    fn current_freq_khz(&self) -> Result<u64, Error> {
        // Average across all CPUs for a better estimate
        let mut total = 0u64;
        let mut count = 0;

        for path in &self.freq_paths {
            if let Ok(s) = fs::read_to_string(path) {
                if let Ok(v) = s.trim().parse::<u64>() {
                    total += v;
                    count += 1;
                }
            }
        }

        if count == 0 {
            return Err(Error::ReadFailed("could not read any CPU freq".into()));
        }
        Ok(total / count)
    }
}

impl PowerReader for CpufreqReader {
    fn name(&self) -> &str {
        "cpufreq"
    }
    fn description(&self) -> &str {
        "CPU power estimate from frequency (ARM/Raspberry Pi)"
    }

    fn is_available(&self) -> bool {
        self.current_freq_khz().is_ok()
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        let freq = self.current_freq_khz()?;
        let ratio = (freq as f64) / (self.freq_max_khz as f64);
        let watts = self.idle_watts + ratio * self.dynamic_watts;

        Ok(vec![PowerSample {
            id: 0,
            kind: self.kind.clone(),
            model: self.model.clone(),
            watts,
        }])
    }
}
