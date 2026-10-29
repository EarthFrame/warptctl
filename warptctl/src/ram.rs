//! RAM power estimation based on capacity and utilization.

use crate::reader::{Error, PowerReader, PowerSample};
use std::sync::Arc;

#[derive(Clone)]
pub struct RamReader {
    total_bytes: u64,
    watts_per_gb: f64,
    kind: Arc<str>,
    model: Arc<str>,
}

impl RamReader {
    pub fn new() -> Result<Self, Error> {
        let total_bytes = crate::system::total_memory_bytes();
        if total_bytes == 0 {
            return Err(Error::NotAvailable("could not determine RAM size".into()));
        }

        // Typical DDR4/DDR5 idle power is ~0.3W - 0.5W per GB.
        // We'll use a conservative default that can be overridden.
        let watts_per_gb = std::env::var("RAM_WATTS_PER_GB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.35);

        let gb = total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        tracing::info!(
            "RAM estimator: {:.0} GB detected, using {:.2}W/GB",
            gb,
            watts_per_gb
        );

        Ok(Self {
            total_bytes,
            watts_per_gb,
            kind: "ram".into(),
            model: format!("{:.0}GB RAM", gb).into(),
        })
    }
}

impl PowerReader for RamReader {
    fn name(&self) -> &str {
        "ram_estimate"
    }

    fn description(&self) -> &str {
        "RAM power estimate based on capacity"
    }

    fn is_available(&self) -> bool {
        self.total_bytes > 0
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        let gb = self.total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        let watts = gb * self.watts_per_gb;

        Ok(vec![PowerSample {
            id: 0,
            kind: self.kind.clone(),
            model: self.model.clone(),
            watts,
        }])
    }
}
