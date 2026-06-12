//! Mock power reader for testing.
//!
//! Provides synthetic power readings when `POWER_DAEMON_TEST_MODE` is set.
//! This allows API testing without requiring actual hardware power sensors.

use crate::reader::{Error, PowerReader, PowerSample};
use std::sync::atomic::{AtomicU64, Ordering};

/// A mock power reader that returns synthetic CPU power readings.
pub struct MockReader {
    counter: AtomicU64,
}

impl Clone for MockReader {
    fn clone(&self) -> Self {
        Self {
            counter: AtomicU64::new(self.counter.load(Ordering::Relaxed)),
        }
    }
}

impl MockReader {
    pub fn new() -> Self {
        Self {
            counter: AtomicU64::new(0),
        }
    }
}

impl PowerReader for MockReader {
    fn name(&self) -> &str {
        "mock"
    }

    fn description(&self) -> &str {
        "Synthetic power readings for testing"
    }

    fn is_available(&self) -> bool {
        true
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        let count = self.counter.fetch_add(1, Ordering::Relaxed);
        // Generate synthetic power between 10W and 50W
        let watts = 10.0 + (count % 40) as f64;

        Ok(vec![PowerSample {
            id: 0,
            kind: "cpu".into(),
            model: "Mock CPU".into(),
            watts,
        }])
    }
}
