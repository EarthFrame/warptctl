//! NVIDIA GPU power via NVML.
//!
//! Compiled in only with --features nvidia. Falls back gracefully
//! if the driver is not present at runtime.

use crate::reader::{Error, PowerReader, PowerSample};

#[cfg(feature = "nvidia")]
use nvml_wrapper::Nvml;

pub struct NvmlReader {
    #[cfg(feature = "nvidia")]
    nvml: Option<Nvml>,
}

impl Clone for NvmlReader {
    fn clone(&self) -> Self {
        // NVML doesn't implement Clone, so re-initialize (silently)
        Self::new_internal()
    }
}

impl NvmlReader {
    pub fn new() -> Self {
        let reader = Self::new_internal();
        #[cfg(feature = "nvidia")]
        if reader.nvml.is_some() {
            let count = reader.nvml.as_ref().unwrap().device_count().unwrap_or(0);
            tracing::info!("NVML: {} GPU(s)", count);
        } else {
            tracing::warn!("NVML unavailable");
        }
        reader
    }

    fn new_internal() -> Self {
        #[cfg(feature = "nvidia")]
        {
            match Nvml::init() {
                Ok(nvml) => NvmlReader { nvml: Some(nvml) },
                Err(_) => NvmlReader { nvml: None },
            }
        }
        #[cfg(not(feature = "nvidia"))]
        {
            NvmlReader {}
        }
    }
}

impl PowerReader for NvmlReader {
    fn name(&self) -> &str { "nvml" }
    fn description(&self) -> &str { "NVIDIA GPU power via NVML" }

    fn is_available(&self) -> bool {
        #[cfg(feature = "nvidia")]
        { self.nvml.is_some() }
        #[cfg(not(feature = "nvidia"))]
        { false }
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        #[cfg(feature = "nvidia")]
        {
            let mut samples = Vec::new();
            if let Some(nvml) = &self.nvml {
                let count = nvml.device_count()
                    .map_err(|e| Error::ReadFailed(e.to_string()))?;

                for i in 0..count {
                    if let Ok(dev) = nvml.device_by_index(i) {
                        let watts = dev.power_usage()
                            .map(|mw| mw as f64 / 1000.0)
                            .unwrap_or(0.0);
                        let model = dev.name().unwrap_or_else(|_| format!("GPU-{}", i));
                        samples.push(PowerSample {
                            id: i,
                            kind: "gpu".into(),
                            model,
                            watts,
                        });
                    }
                }
            }
            Ok(samples)
        }
        #[cfg(not(feature = "nvidia"))]
        {
            Ok(Vec::new())
        }
    }
}
