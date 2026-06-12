//! Intel/AMD RAPL (Running Average Power Limit) reader.
//!
//! Reads energy counters from /sys/class/powercap/ and computes power
//! as ΔEnergy / ΔTime. Works on Intel and AMD x86 Linux systems.
//!
//! Fallback: When sysfs powercap is unavailable, reads directly from MSRs
//! (Model Specific Registers) via /dev/cpu/*/msr. This requires root or
//! the msr kernel module loaded.

#[cfg(target_os = "linux")]
use crate::reader::{Error, PowerReader, PowerSample};
#[cfg(target_os = "linux")]
use std::{
    collections::HashSet,
    fs,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

// RAPL MSR addresses
#[cfg(target_os = "linux")]
const MSR_RAPL_POWER_UNIT: u32 = 0x606;
#[cfg(target_os = "linux")]
const MSR_PKG_ENERGY_STATUS: u32 = 0x611;

#[cfg(target_os = "linux")]
#[derive(Clone)]
struct Domain {
    path: PathBuf,
    last_energy_uj: u64,
    last_read: Instant,
    max_energy_uj: u64, // counter wrap point (from max_energy_range_uj); 0 if unknown
}

#[cfg(target_os = "linux")]
#[derive(Clone)]
struct MsrDomain {
    cpu_id: u32,
    last_energy: u64,
    last_read: Instant,
    energy_units: f64, // joules per MSR energy unit
}

#[cfg(target_os = "linux")]
#[derive(Clone)]
pub struct RaplReader {
    domains: Mutex<Vec<Domain>>,
    msr_domains: Mutex<Vec<MsrDomain>>,
    use_msr: bool,
}

#[cfg(target_os = "linux")]
impl RaplReader {
    pub fn new() -> Result<Self, Error> {
        // First try sysfs (preferred - more accurate with pre-computed power)
        match Self::try_sysfs() {
            Ok(domains) => {
                tracing::info!("RAPL: found {} domain(s) via sysfs", domains.len());
                return Ok(Self {
                    domains: Mutex::new(domains),
                    msr_domains: Mutex::new(Vec::new()),
                    use_msr: false,
                });
            }
            Err(e) => {
                tracing::debug!("RAPL sysfs unavailable: {}", e);
            }
        }

        // Fallback to MSR direct access
        match Self::try_msr() {
            Ok(msr_domains) => {
                tracing::info!("RAPL: found {} domain(s) via MSR", msr_domains.len());
                return Ok(Self {
                    domains: Mutex::new(Vec::new()),
                    msr_domains: Mutex::new(msr_domains),
                    use_msr: true,
                });
            }
            Err(e) => {
                tracing::debug!("RAPL MSR unavailable: {}", e);
            }
        }

        Err(Error::NotAvailable(
            "RAPL not available (no powercap sysfs or MSR access)".into(),
        ))
    }

    fn try_sysfs() -> Result<Vec<Domain>, Error> {
        let base = std::path::Path::new("/sys/class/powercap");
        if !base.exists() {
            return Err(Error::NotAvailable("no /sys/class/powercap".into()));
        }

        let mut domains = Vec::new();
        for entry in fs::read_dir(base)
            .map_err(|e| Error::NotAvailable(e.to_string()))?
            .flatten()
        {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            // Top-level package domains only (no sub-domains like intel-rapl:0:0)
            if (name.starts_with("intel-rapl:") || name.starts_with("amd-rapl:"))
                && name.chars().filter(|&c| c == ':').count() == 1
            {
                let energy_path = path.join("energy_uj");
                let initial = read_energy_uj(&energy_path)?;
                // Counter wrap point; 0 if the kernel doesn't expose it.
                let max_energy_uj = read_energy_uj(&path.join("max_energy_range_uj")).unwrap_or(0);
                domains.push(Domain {
                    path,
                    last_energy_uj: initial,
                    last_read: Instant::now(),
                    max_energy_uj,
                });
            }
        }

        if domains.is_empty() {
            return Err(Error::NotAvailable("no RAPL domains found".into()));
        }

        Ok(domains)
    }

    /// Which physical chip (package) a logical CPU belongs to.
    ///
    /// Reads the kernel-provided topology label. Returns None if the file is
    /// missing (older kernels / unusual platforms), in which case the caller
    /// falls back to treating the CPU as its own package.
    fn package_id(cpu_id: usize) -> Option<u32> {
        let path = format!(
            "/sys/devices/system/cpu/cpu{}/topology/physical_package_id",
            cpu_id
        );
        fs::read_to_string(path).ok()?.trim().parse().ok()
    }

    fn try_msr() -> Result<Vec<MsrDomain>, Error> {
        // Check if we have access to MSRs
        let msr0 = PathBuf::from("/dev/cpu/0/msr");
        if !msr0.exists() {
            return Err(Error::NotAvailable("MSR device not available".into()));
        }

        // Read power units from CPU 0
        let energy_units = Self::read_msr_power_units()?;

        let mut domains = Vec::new();
        let mut seen_packages = HashSet::new();

        // Enumerate all logical CPUs and create one MSR domain per physical
        // package. The energy MSR is package-scoped, so reading it from every
        // core of the same chip would count that chip's power multiple times.
        for cpu_id in 0..256 {
            let msr_path = PathBuf::from(format!("/dev/cpu/{}/msr", cpu_id));
            if !msr_path.exists() {
                if cpu_id == 0 {
                    // CPU 0 must exist if we got here
                    continue;
                }
                break;
            }

            // Skip this CPU if we've already recorded a domain for its package.
            // If the kernel doesn't expose the package id, fall back to treating
            // the CPU as its own package (cpu_id keeps it unique).
            let package = Self::package_id(cpu_id).unwrap_or(cpu_id as u32);
            if !seen_packages.insert(package) {
                continue;
            }

            // Try to read initial energy value
            match Self::read_msr_u64(cpu_id, MSR_PKG_ENERGY_STATUS) {
                Ok(initial_energy) => {
                    domains.push(MsrDomain {
                        cpu_id: cpu_id as u32,
                        last_energy: initial_energy,
                        last_read: Instant::now(),
                        energy_units,
                    });
                }
                Err(e) => {
                    tracing::debug!("Could not read MSR for CPU {}: {}", cpu_id, e);
                    // Continue trying other CPUs
                }
            }
        }

        if domains.is_empty() {
            return Err(Error::NotAvailable("no MSR RAPL domains accessible".into()));
        }

        Ok(domains)
    }

    fn read_msr_u64(cpu_id: usize, msr: u32) -> Result<u64, Error> {
        let path = format!("/dev/cpu/{}/msr", cpu_id);
        let mut file = fs::File::open(&path)
            .map_err(|e| Error::ReadFailed(format!("open {}: {}", path, e)))?;

        file.seek(SeekFrom::Start(msr as u64))
            .map_err(|e| Error::ReadFailed(format!("seek {}: {}", msr, e)))?;

        let mut buf = [0u8; 8];
        file.read_exact(&mut buf)
            .map_err(|e| Error::ReadFailed(format!("read {}: {}", path, e)))?;

        Ok(u64::from_le_bytes(buf))
    }

    fn read_msr_power_units() -> Result<f64, Error> {
        let raw = Self::read_msr_u64(0, MSR_RAPL_POWER_UNIT)?;
        // Bits 8:12 contain the energy unit
        let energy_unit = ((raw >> 8) & 0x1f) as u32;
        // Energy unit = 1 / (2 ^ unit_exponent) joules
        // Default is 15.3 microjoules (exponent 0x17 = 23)
        let exponent = if energy_unit == 0 { 0x17 } else { energy_unit };
        Ok(1.0 / (2f64.powi(exponent as i32)))
    }
}

#[cfg(target_os = "linux")]
fn read_energy_uj(path: &std::path::Path) -> Result<u64, Error> {
    fs::read_to_string(path)
        .map_err(|e| Error::ReadFailed(format!("{}: {}", path.display(), e)))?
        .trim()
        .parse()
        .map_err(|e| Error::ReadFailed(format!("parse: {}", e)))
}

#[cfg(target_os = "linux")]
impl PowerReader for RaplReader {
    fn name(&self) -> &str {
        "rapl"
    }

    fn description(&self) -> &str {
        if self.use_msr {
            "Intel/AMD RAPL energy counters (MSR mode)"
        } else {
            "Intel/AMD RAPL energy counters"
        }
    }

    fn is_available(&self) -> bool {
        if self.use_msr {
            PathBuf::from("/dev/cpu/0/msr").exists()
        } else {
            std::path::Path::new("/sys/class/powercap").exists()
        }
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        if self.use_msr {
            self.read_msr()
        } else {
            self.read_sysfs()
        }
    }
}

#[cfg(target_os = "linux")]
impl RaplReader {
    fn read_sysfs(&self) -> Result<Vec<PowerSample>, Error> {
        let mut domains = self.domains.lock().unwrap();
        let mut samples = Vec::new();

        for (idx, domain) in domains.iter_mut().enumerate() {
            let energy_path = domain.path.join("energy_uj");
            let energy_uj = read_energy_uj(&energy_path)?;
            let elapsed = domain.last_read.elapsed();

            // Need at least one prior reading to compute delta
            let watts = if elapsed > Duration::from_millis(100) {
                // The counter wraps at max_energy_uj (a chip-specific value, not
                // a power of two). On wrap (new < old) add the range back to
                // recover the true delta; if the wrap point is unknown, skip
                // this sample rather than emit a giant spike.
                let delta = if energy_uj >= domain.last_energy_uj {
                    energy_uj - domain.last_energy_uj
                } else if domain.max_energy_uj > 0 {
                    energy_uj + domain.max_energy_uj - domain.last_energy_uj
                } else {
                    0
                };
                (delta as f64 / 1e6) / elapsed.as_secs_f64()
            } else {
                0.0
            };

            domain.last_energy_uj = energy_uj;
            domain.last_read = Instant::now();

            samples.push(PowerSample {
                id: idx as u32,
                kind: "cpu".into(),
                model: "RAPL package".into(),
                watts: watts.max(0.0),
            });
        }

        Ok(samples)
    }

    fn read_msr(&self) -> Result<Vec<PowerSample>, Error> {
        let mut domains = self.msr_domains.lock().unwrap();
        let mut samples = Vec::new();

        for domain in domains.iter_mut() {
            let energy_raw = Self::read_msr_u64(domain.cpu_id as usize, MSR_PKG_ENERGY_STATUS)?;
            let elapsed = domain.last_read.elapsed();

            // The lower 32 bits contain the energy counter (wraps around)
            let energy = energy_raw & 0xFFFFFFFF;

            let watts = if elapsed > Duration::from_millis(100) {
                // 32-bit counter: mask the delta back to 32 bits so a wraparound
                // (new < old) yields the small real delta, not a ~2^64 spike.
                let delta = energy.wrapping_sub(domain.last_energy & 0xFFFFFFFF) & 0xFFFFFFFF;
                let joules = (delta as f64) * domain.energy_units;
                joules / elapsed.as_secs_f64()
            } else {
                0.0
            };

            domain.last_energy = energy;
            domain.last_read = Instant::now();

            samples.push(PowerSample {
                id: domain.cpu_id,
                kind: "cpu".into(),
                model: format!("RAPL package (CPU {})", domain.cpu_id),
                watts: watts.max(0.0),
            });
        }

        Ok(samples)
    }
}
