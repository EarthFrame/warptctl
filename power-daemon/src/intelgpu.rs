//! Intel iGPU power estimation (Linux).
//!
//! Intel integrated GPUs don't expose direct power sensors on most consumer
//! hardware. We estimate power from GPU frequency using the same approach
//! as cpufreq for CPUs.
//!
//! Sources:
//!   - /sys/class/drm/card*/gt_cur_freq_mhz (current frequency)
//!   - /sys/class/drm/card*/gt_max_freq_mhz (maximum frequency)
//!   - /sys/class/drm/card*/gt_act_freq_mhz (actual frequency, if available)
//!
//! Power estimation formula:
//!   P = P_idle + (freq / freq_max) * P_dynamic
//!
//! Constants are tuned for typical Intel UHD/Iris Xe integrated graphics.
//! Override via environment variables:
//!   INTEL_GPU_IDLE_WATTS    (default: 0.5)
//!   INTEL_GPU_DYNAMIC_WATTS (default: 15.0)

use crate::reader::{Error, PowerReader, PowerSample};
use std::fs;

#[derive(Clone)]
struct GpuDevice {
    card_id: u32,
    cur_freq_path: std::path::PathBuf,
    max_freq_path: std::path::PathBuf,
    model: String,
}

#[derive(Clone)]
pub struct IntelGpuReader {
    devices: Vec<GpuDevice>,
    idle_watts: f64,
    dynamic_watts: f64,
}

impl IntelGpuReader {
    pub fn new() -> Result<Self, Error> {
        let mut devices = Vec::new();

        // Enumerate all DRM cards looking for Intel GPUs
        let drm_base = std::path::Path::new("/sys/class/drm");
        if !drm_base.exists() {
            return Err(Error::NotAvailable("no /sys/class/drm".into()));
        }

        for entry in fs::read_dir(drm_base)
            .map_err(|e| Error::NotAvailable(e.to_string()))?
            .flatten()
        {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

            // Only look for cardN (not cardN-HDMI, etc.)
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }

            // Extract card number
            let card_num: u32 = name
                .trim_start_matches("card")
                .parse()
                .unwrap_or_else(|_| {
                    name.chars()
                        .skip(4)
                        .take_while(|c| c.is_ascii_digit())
                        .collect::<String>()
                        .parse()
                        .unwrap_or(0)
                });

            // Check if this is an Intel GPU by looking at vendor
            let vendor_path = path.join("device/vendor");
            let vendor = fs::read_to_string(&vendor_path)
                .unwrap_or_default()
                .trim()
                .to_lowercase();

            // Intel vendor ID is 0x8086
            if vendor != "0x8086" && !vendor.contains("8086") {
                continue;
            }

            // Check for Intel GPU frequency interface
            let cur_freq_path = path.join("gt_cur_freq_mhz");
            let max_freq_path = path.join("gt_max_freq_mhz");

            if !cur_freq_path.exists() || !max_freq_path.exists() {
                // Try alternate paths
                let device_path = path.join("device");
                let cur_alt = device_path.join("gt_cur_freq_mhz");
                let max_alt = device_path.join("gt_max_freq_mhz");

                if cur_alt.exists() && max_alt.exists() {
                    // Will use alternate paths below
                } else {
                    continue;
                }
            }

            // Get model name
            let model = Self::detect_gpu_model(&path, card_num);

            devices.push(GpuDevice {
                card_id: card_num,
                cur_freq_path: cur_freq_path.clone(),
                max_freq_path: max_freq_path.clone(),
                model,
            });
        }

        if devices.is_empty() {
            return Err(Error::NotAvailable("no Intel GPU found".into()));
        }

        // Power estimation constants - tunable via environment
        let idle_watts = std::env::var("INTEL_GPU_IDLE_WATTS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.5);

        let dynamic_watts = std::env::var("INTEL_GPU_DYNAMIC_WATTS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(15.0);

        tracing::info!(
            "Intel GPU: found {} device(s), idle={:.1}W, dynamic={:.1}W",
            devices.len(),
            idle_watts,
            dynamic_watts
        );

        Ok(Self {
            devices,
            idle_watts,
            dynamic_watts,
        })
    }

    fn detect_gpu_model(path: &std::path::Path, card_num: u32) -> String {
        // Try to get the GPU model name from various sources
        let device_path = path.join("device");

        // Try product_name first (if driver exposes it)
        if let Ok(name) = fs::read_to_string(device_path.join("product_name")) {
            return name.trim().to_string();
        }

        // Try reading from device ID
        if let Ok(device) = fs::read_to_string(device_path.join("device")) {
            let device_id = device.trim().to_lowercase();
            // Map some common Intel device IDs to names
            return Self::device_id_to_name(&device_id);
        }

        // Fallback: use revision or card number
        format!("Intel GPU card{}", card_num)
    }

    fn device_id_to_name(device_id: &str) -> String {
        // Common Intel integrated GPU device IDs (hex without 0x prefix)
        let id = device_id.trim_start_matches("0x");

        match id {
            // 8th Gen and earlier
            "3e90" | "3e91" | "3e92" | "3e93" | "3e94" | "3e96" | "3e9b" | "3ea5" | "3ea8" => {
                "Intel UHD Graphics 620/630".into()
            }
            // 9th Gen
            "5a52" | "5a5a" | "5a40" | "5a50" | "5a54" | "5a5c" => {
                "Intel Gemini Lake (UHD 600/605)".into()
            }
            // 10th Gen (Ice Lake)
            "8a50" | "8a51" | "8a52" | "8a53" | "8a54" | "8a56" | "8a57" | "8a58"
            | "8a59" | "8a5a" | "8a5b" | "8a5c" | "8a5d" => "Intel Iris Plus Graphics (Ice Lake)".into(),
            // 11th Gen (Rocket Lake)
            "4c80" | "4c8a" | "4c8b" | "4c8c" | "4c90" | "4c9a" | "4c9b" => {
                "Intel UHD Graphics (Rocket Lake)".into()
            }
            // 11th Gen (Tiger Lake)
            "9a40" | "9a49" | "9a60" | "9a68" | "9a70" | "9a78" => "Intel Iris Xe Graphics".into(),
            // 12th Gen (Alder Lake)
            "4680" | "4682" | "4688" | "468a" | "468b" | "4690" | "4692" | "4693" => {
                "Intel UHD/Iris Xe (Alder Lake)".into()
            }
            // 13th Gen (Raptor Lake)
            "a720" | "a721" | "a7a0" | "a7a1" | "a7a8" | "a7a9" | "a780" | "a781"
            | "a782" | "a783" | "a788" | "a789" => "Intel Iris Xe (Raptor Lake)".into(),
            // Arc (discrete)
            "5690" | "5691" | "5692" | "5693" | "5694" | "5695" => {
                "Intel Arc Graphics".into()
            }
            _ => format!("Intel GPU (0x{})", id),
        }
    }

    fn read_freq_mhz(path: &std::path::PathBuf) -> Result<u64, Error> {
        let content = fs::read_to_string(path)
            .map_err(|e| Error::ReadFailed(format!("{}: {}", path.display(), e)))?;

        content
            .trim()
            .parse()
            .map_err(|e| Error::ReadFailed(format!("parse {}: {}", path.display(), e)))
    }
}

impl PowerReader for IntelGpuReader {
    fn name(&self) -> &str {
        "intelgpu"
    }

    fn description(&self) -> &str {
        "Intel GPU power estimate from frequency"
    }

    fn is_available(&self) -> bool {
        !self.devices.is_empty()
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        let mut samples = Vec::new();

        for dev in &self.devices {
            let cur_freq = Self::read_freq_mhz(&dev.cur_freq_path)?;

            // Get max freq - cache it on first read if we wanted optimization
            let max_freq = Self::read_freq_mhz(&dev.max_freq_path).unwrap_or_else(|_| {
                // Fallback: typical Intel GPU max is 1200-1500 MHz
                1200
            });

            if max_freq == 0 {
                continue;
            }

            let ratio = (cur_freq as f64) / (max_freq as f64);
            let watts = self.idle_watts + ratio * self.dynamic_watts;

            samples.push(PowerSample {
                id: dev.card_id,
                kind: "gpu".into(),
                model: dev.model.clone(),
                watts: watts.max(0.0),
            });
        }

        if samples.is_empty() {
            return Err(Error::ReadFailed("no Intel GPU power readings available".into()));
        }

        Ok(samples)
    }
}
