//! NVIDIA GPU power via NVML.
//!
//! Compiled in only with --features nvidia. Falls back gracefully
//! if the driver is not present at runtime.

use crate::reader::{Error, PowerReader, PowerSample};

#[cfg(feature = "nvidia")]
use nvml_wrapper::Nvml;

#[derive(Clone)]
pub struct NvmlReader {
    #[cfg(feature = "nvidia")]
    nvml: Option<Nvml>,
}

impl NvmlReader {
    pub fn new() -> Self {
        #[cfg(feature = "nvidia")]
        {
            match Nvml::init() {
                Ok(nvml) => {
                    let count = nvml.device_count().unwrap_or(0);
                    tracing::info!("NVML: {} GPU(s)", count);
                    return NvmlReader { nvml: Some(nvml) };
                }
                Err(e) => {
                    tracing::warn!("NVML unavailable: {}", e);
                    return NvmlReader { nvml: None };
                }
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
