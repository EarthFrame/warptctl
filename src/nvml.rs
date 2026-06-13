//! NVIDIA GPU power via NVML.
//!
//! Compiled in only with --features nvidia. Falls back gracefully
//! if the driver is not present at runtime.

use crate::reader::{Error, PowerReader, PowerSample};
use std::sync::Arc;

#[cfg(feature = "nvidia")]
use nvml_wrapper::Nvml;

pub struct NvmlReader {
    #[cfg(feature = "nvidia")]
    nvml: Option<Nvml>,
    #[cfg(feature = "nvidia")]
    devices: Vec<(u32, Arc<str>)>, // (index, model)
    kind: Arc<str>,
}

impl Clone for NvmlReader {
    fn clone(&self) -> Self {
        // NVML doesn't implement Clone, so re-initialize (silently)
        Self::new_internal()
    }
}

impl NvmlReader {
    pub fn new() -> Self {
        #[cfg_attr(not(feature = "nvidia"), allow(unused_mut))]
        let mut reader = Self::new_internal();
        #[cfg(feature = "nvidia")]
        if let Some(nvml) = &reader.nvml {
            if let Ok(count) = nvml.device_count() {
                tracing::info!("NVML: {} GPU(s)", count);
                for i in 0..count {
                    if let Ok(dev) = nvml.device_by_index(i) {
                        let model = dev.name().unwrap_or_else(|_| format!("GPU-{}", i));
                        reader.devices.push((i, model.into()));
                    }
                }
            }
        } else {
            tracing::warn!("NVML unavailable");
        }
        reader
    }

    fn new_internal() -> Self {
        #[cfg(feature = "nvidia")]
        {
            match Nvml::init() {
                Ok(nvml) => NvmlReader {
                    nvml: Some(nvml),
                    devices: Vec::new(),
                    kind: "gpu".into(),
                },
                Err(_) => NvmlReader {
                    nvml: None,
                    devices: Vec::new(),
                    kind: "gpu".into(),
                },
            }
        }
        #[cfg(not(feature = "nvidia"))]
        {
            NvmlReader { kind: "gpu".into() }
        }
    }
}

impl PowerReader for NvmlReader {
    fn name(&self) -> &str {
        "nvml"
    }
    fn description(&self) -> &str {
        "NVIDIA GPU power via NVML"
    }

    fn is_available(&self) -> bool {
        #[cfg(feature = "nvidia")]
        {
            self.nvml.is_some()
        }
        #[cfg(not(feature = "nvidia"))]
        {
            false
        }
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        #[cfg(feature = "nvidia")]
        {
            let mut samples = Vec::with_capacity(self.devices.len());
            if let Some(nvml) = &self.nvml {
                for (i, model) in &self.devices {
                    if let Ok(dev) = nvml.device_by_index(*i) {
                        let watts = dev
                            .power_usage()
                            .map(|mw| mw as f64 / 1000.0)
                            .unwrap_or(0.0);
                        samples.push(PowerSample {
                            id: *i,
                            kind: self.kind.clone(),
                            model: model.clone(),
                            watts,
                        });
                    }
                }
            }
            Ok(samples)
        }
        #[cfg(not(feature = "nvidia"))]
        {
            let _ = &self.kind; // silence unused field warning
            Ok(Vec::new())
        }
    }
}
