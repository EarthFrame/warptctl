//! NVIDIA GPU power via NVML.
//!
//! NVML is compiled in by default and loads `libnvidia-ml.so` at runtime.
//! On hosts without an NVIDIA driver or GPU, the reader stays inactive with
//! a clear log line at startup.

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
        // NVML doesn't implement Clone, so re-initialize (logging is startup-only)
        Self::new_internal()
    }
}

impl NvmlReader {
    pub fn new() -> Self {
        #[cfg(feature = "nvidia")]
        {
            let mut reader = Self::new_internal();
            reader.discover_devices();
            reader
        }
        #[cfg(not(feature = "nvidia"))]
        {
            tracing::info!(
                "NVML: not compiled in (rebuild with default features for NVIDIA GPU support)"
            );
            NvmlReader { kind: "gpu".into() }
        }
    }

    #[cfg(feature = "nvidia")]
    fn discover_devices(&mut self) {
        let Some(nvml) = self.nvml.as_ref() else {
            return;
        };

        match nvml.device_count() {
            Ok(0) => {
                tracing::info!(
                    "NVML: NVIDIA driver loaded but no GPUs detected — skipping GPU power"
                );
                self.nvml = None;
            }
            Ok(count) => {
                tracing::info!("NVML: {} NVIDIA GPU(s) detected", count);
                for i in 0..count {
                    match nvml.device_by_index(i) {
                        Ok(dev) => {
                            let model = dev.name().unwrap_or_else(|_| format!("GPU-{}", i));
                            self.devices.push((i, model.into()));
                        }
                        Err(e) => {
                            tracing::warn!("NVML: failed to open GPU {}: {}", i, e);
                        }
                    }
                }
                if self.devices.is_empty() {
                    tracing::info!("NVML: no readable GPUs — skipping GPU power");
                    self.nvml = None;
                }
            }
            Err(e) => {
                tracing::info!(
                    "NVML: driver loaded but GPU enumeration failed — {} — skipping GPU power",
                    e
                );
                self.nvml = None;
            }
        }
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
                Err(e) => {
                    tracing::info!(
                        "NVML: not available — {} (normal on CPU-only hosts; install the NVIDIA driver on GPU nodes)",
                        e
                    );
                    NvmlReader {
                        nvml: None,
                        devices: Vec::new(),
                        kind: "gpu".into(),
                    }
                }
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
            self.nvml.is_some() && !self.devices.is_empty()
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
                    match nvml.device_by_index(*i) {
                        Ok(dev) => {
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
                        Err(e) => {
                            return Err(Error::ReadFailed(format!(
                                "NVML GPU {} power read failed: {}",
                                i, e
                            )));
                        }
                    }
                }
            }
            Ok(samples)
        }
        #[cfg(not(feature = "nvidia"))]
        {
            let _ = &self.kind;
            Ok(Vec::new())
        }
    }
}
