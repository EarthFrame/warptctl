//! Core abstraction for power measurement sources.
//!
//! Any platform-specific reader implements `PowerReader`. The daemon
//! composes readers at startup based on what's available on the system.

use std::fmt;
use std::sync::Arc;

/// A power reading from one component (cpu, gpu, etc.)
#[derive(Debug, Clone)]
pub struct PowerSample {
    pub id: u32,
    pub kind: Arc<str>,  // "cpu", "gpu", "soc", etc.
    pub model: Arc<str>,
    pub watts: f64,
}

#[derive(Debug)]
pub enum Error {
    NotAvailable(String),
    ReadFailed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::NotAvailable(msg) => write!(f, "not available: {}", msg),
            Error::ReadFailed(msg) => write!(f, "read failed: {}", msg),
        }
    }
}

/// Any power source — RAPL, Tegra, NVML, powermetrics — implements this.
pub trait PowerReader: Send + Sync + dyn_clone::DynClone {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn is_available(&self) -> bool;
    fn read(&self) -> Result<Vec<PowerSample>, Error>;
}

dyn_clone::clone_trait_object!(PowerReader);
