//! Windows power monitoring.
//!
//! Windows provides multiple power APIs:
//!   - CallNtPowerInformation (BatteryDischargeRate for laptops)
//!   - WMI Win32_PowerMeter (server systems with BMC)
//!   - RAPL via Windows hypervisor interfaces (for Windows 10/11 on modern CPUs)
//!
//! This implementation focuses on widely-available APIs that work
//! on Windows 10+ across x86 and ARM architectures.

use crate::reader::{Error, PowerReader, PowerSample};
use std::sync::Mutex;

// Battery discharge rate gives us total system power for laptops
// Note: This requires administrator privileges on some systems

#[derive(Clone)]
pub struct WindowsReader {
    last_sample: Mutex<Option<WindowsSample>>,
}

#[derive(Clone)]
struct WindowsSample {
    watts: f64,
    is_battery_based: bool,
    has_gpu: bool,
}

impl WindowsReader {
    pub fn new() -> Result<Self, Error> {
        // Check if we're on Windows (compilation guard should handle this,
        // but runtime check helps with debugging)
        if !cfg!(target_os = "windows") {
            return Err(Error::NotAvailable("not Windows".into()));
        }

        // Probe for available power APIs
        let probe_result = Self::probe_power_sources();

        if probe_result.is_none() {
            return Err(Error::NotAvailable(
                "no Windows power monitoring available (try running as admin)".into(),
            ));
        }

        tracing::info!("Windows power monitoring: available");
        Ok(Self {
            last_sample: Mutex::new(None),
        })
    }

    fn probe_power_sources() -> Option<()> {
        // Try to read battery discharge rate (laptops)
        if Self::read_battery_power().is_ok() {
            return Some(());
        }

        // If we have WMI feature enabled, try WMI-based monitoring
        #[cfg(feature = "wmi")]
        if Self::probe_wmi().is_ok() {
            return Some(());
        }

        // At minimum, we can estimate from CPU count
        if Self::can_estimate_cpu() {
            return Some(());
        }

        None
    }

    /// Read battery discharge rate (total system power)
    fn read_battery_power() -> Result<f64, Error> {
        use windows::Win32::System::Power::GetSystemPowerStatus;
        use windows::Win32::System::Power::SYSTEM_POWER_STATUS;

        let mut power_status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };

        let result = unsafe { GetSystemPowerStatus(&mut power_status) };

        if result.is_err() {
            return Err(Error::ReadFailed("GetSystemPowerStatus failed".into()));
        }

        // Check if on battery power
        // ACLineStatus: 0 = offline (battery), 1 = online (AC), 255 = unknown
        let is_on_battery = power_status.ACLineStatus == 0;

        if !is_on_battery {
            return Err(Error::NotAvailable("not on battery power".into()));
        }

        // BatteryLifePercent gives us remaining charge, but not discharge rate
        // For discharge rate, we'd need more advanced APIs
        // For now, return a placeholder that indicates battery mode
        // In a production implementation, use CallNtPowerInformation with proper setup

        // This is a simplified estimate - on battery we know we're consuming power
        // but we can't measure it directly without more advanced APIs
        Err(Error::NotAvailable("battery discharge rate not available via simple API".into()))
    }

    /// Check if we can estimate CPU power
    fn can_estimate_cpu() -> bool {
        // On Windows, we can always estimate based on processor count
        // More sophisticated methods would require performance counters
        true
    }

    /// Estimate CPU power based on processor count
    fn estimate_cpu_power() -> Result<f64, Error> {
        use windows::Win32::System::SystemInformation::GetNativeSystemInfo;
        use windows::Win32::System::SystemInformation::SYSTEM_INFO;

        // Get processor count for scaling estimates
        let mut sys_info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        unsafe { GetNativeSystemInfo(&mut sys_info) };
        let num_cpus = sys_info.dwNumberOfProcessors as usize;

        // Typical TDP ranges per core: 5-15W for desktop, 2-5W for mobile
        // We'll use a conservative estimate
        let tdp_per_core = 5.0; // watts
        let max_cpu_power = num_cpus as f64 * tdp_per_core;

        // Without real-time utilization data, we estimate
        // In a production implementation, use PDH (Performance Data Helper) APIs
        Ok(max_cpu_power * 0.3) // Assume 30% utilization as baseline
    }

    #[cfg(feature = "wmi")]
    fn probe_wmi() -> Result<(), Error> {
        // WMI is feature-gated; if enabled, we could query MSProcessor or Win32_PowerMeter
        // For now, this is a placeholder
        Err(Error::NotAvailable("WMI not yet implemented".into()))
    }

    #[cfg(feature = "wmi")]
    fn read_wmi_power() -> Result<f64, Error> {
        Err(Error::NotAvailable("WMI not yet implemented".into()))
    }
}

impl PowerReader for WindowsReader {
    fn name(&self) -> &str {
        "windows"
    }

    fn description(&self) -> &str {
        "Windows power monitoring (battery/CPU estimation)"
    }

    fn is_available(&self) -> bool {
        Self::probe_power_sources().is_some()
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        let mut samples = Vec::new();
        let mut total_watts = 0.0;
        let mut has_battery_reading = false;

        // Try battery discharge rate first (most accurate for laptops on battery)
        match Self::read_battery_power() {
            Ok(watts) => {
                total_watts = watts;
                has_battery_reading = true;
                samples.push(PowerSample {
                    id: 0,
                    kind: "soc".into(),
                    model: "System Total (battery)".into(),
                    watts,
                });
            }
            Err(_) => {
                // Not on battery, fall back to estimation
                if let Ok(cpu_watts) = Self::estimate_cpu_power() {
                    total_watts = cpu_watts;
                    samples.push(PowerSample {
                        id: 0,
                        kind: "cpu".into(),
                        model: "CPU (estimated)".into(),
                        watts: cpu_watts,
                    });
                }
            }
        }

        #[cfg(feature = "wmi")]
        {
            // If WMI is available, try to get more detailed readings
            match Self::read_wmi_power() {
                Ok(watts) => {
                    if !has_battery_reading {
                        total_watts = watts;
                    }
                }
                Err(_) => {}
            }
        }

        if samples.is_empty() {
            return Err(Error::ReadFailed(
                "no Windows power readings available".into(),
            ));
        }

        // Update last sample tracking
        if let Ok(mut last) = self.last_sample.lock() {
            *last = Some(WindowsSample {
                watts: total_watts,
                is_battery_based: has_battery_reading,
                has_gpu: false,
            });
        }

        Ok(samples)
    }
}
