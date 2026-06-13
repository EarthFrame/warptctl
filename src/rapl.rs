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
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::{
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
    energy_uj_path: PathBuf,
    kind: Arc<str>,
    model: Arc<str>,
    last_energy_uj: u64,
    max_energy_uj: u64, // counter wrap point (from max_energy_range_uj); 0 if unknown
    last_read: Instant,
}

#[cfg(target_os = "linux")]
struct MsrDomain {
    cpu_id: u32,
    file: fs::File,
    kind: Arc<str>,
    model: Arc<str>,
    last_energy: u64,
    last_read: Instant,
    energy_units: f64, // joules per MSR energy unit
}

// We need to implement Clone manually because File is not Clone
#[cfg(target_os = "linux")]
impl Clone for MsrDomain {
    fn clone(&self) -> Self {
        Self {
            cpu_id: self.cpu_id,
            file: self
                .file
                .try_clone()
                .expect("failed to clone MSR file handle"),
            kind: self.kind.clone(),
            model: self.model.clone(),
            last_energy: self.last_energy,
            last_read: self.last_read,
            energy_units: self.energy_units,
        }
    }
}

#[cfg(target_os = "linux")]
pub struct RaplReader {
    domains: Mutex<Vec<Domain>>,
    msr_domains: Mutex<Vec<MsrDomain>>,
    use_msr: bool,
}

#[cfg(target_os = "linux")]
impl Clone for RaplReader {
    fn clone(&self) -> Self {
        Self {
            domains: Mutex::new(self.domains.lock().unwrap().clone()),
            msr_domains: Mutex::new(self.msr_domains.lock().unwrap().clone()),
            use_msr: self.use_msr,
        }
    }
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
        // Use a recursive search or walk to find all energy_uj files
        // RAPL domains are structured as:
        // intel-rapl:0 (package-0)
        //   intel-rapl:0:0 (core)
        //   intel-rapl:0:1 (dram)
        for entry in fs::read_dir(base)
            .map_err(|e| Error::NotAvailable(e.to_string()))?
            .flatten()
        {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

            if name.starts_with("intel-rapl:") || name.starts_with("amd-rapl:") {
                let domain_name = fs::read_to_string(path.join("name")).unwrap_or_default();
                let domain_name = domain_name.trim();

                // Map RAPL domain names to our component kinds
                let kind = match domain_name {
                    "package-0" | "package-1" | "package-2" | "package-3" => "cpu",
                    "dram" => "ram",
                    "core" => "cpu_core", // specific core domain
                    "uncore" => "cpu_uncore",
                    _ => "other",
                };

                // We only care about package and dram for now to avoid double counting
                // (package usually includes core + uncore + dram on some chips,
                // but on others dram is separate).
                if kind == "cpu" || kind == "ram" {
                    let energy_path = path.join("energy_uj");
                    if energy_path.exists() {
                        let initial = read_energy_uj(&energy_path)?;
                        let max_energy_uj =
                            read_energy_uj(&path.join("max_energy_range_uj")).unwrap_or(0);
                        let kind_arc: Arc<str> = kind.into();
                        domains.push(Domain {
                            energy_uj_path: energy_path,
                            model: format!("RAPL {}", kind_arc).into(),
                            kind: kind_arc,
                            last_energy_uj: initial,
                            max_energy_uj,
                            last_read: Instant::now(),
                        });
                    }
                }
            }
        }

        if domains.is_empty() {
            return Err(Error::NotAvailable("no RAPL domains found".into()));
        }

        Ok(domains)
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

        // Enumerate one logical CPU per physical package. The energy MSR is
        // package-scoped, so reading it from every core of the same chip
        // would count that chip's power multiple times.
        for cpu_id in crate::system::first_cpu_per_package() {
            let path = format!("/dev/cpu/{}/msr", cpu_id);
            let mut file = match fs::File::open(&path) {
                Ok(f) => f,
                Err(e) => {
                    tracing::debug!("Could not open MSR for CPU {}: {}", cpu_id, e);
                    continue;
                }
            };

            // Try to read initial energy value
            match Self::read_msr_file_u64(&mut file, MSR_PKG_ENERGY_STATUS) {
                Ok(initial_energy) => {
                    domains.push(MsrDomain {
                        cpu_id: cpu_id as u32,
                        file,
                        kind: "cpu".into(),
                        model: format!("RAPL package (CPU {})", cpu_id).into(),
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

    fn read_msr_file_u64(file: &mut fs::File, msr: u32) -> Result<u64, Error> {
        file.seek(SeekFrom::Start(msr as u64))
            .map_err(|e| Error::ReadFailed(format!("seek {}: {}", msr, e)))?;

        let mut buf = [0u8; 8];
        file.read_exact(&mut buf)
            .map_err(|e| Error::ReadFailed(format!("read MSR {}: {}", msr, e)))?;

        Ok(u64::from_le_bytes(buf))
    }

    fn read_msr_u64(cpu_id: usize, msr: u32) -> Result<u64, Error> {
        let path = format!("/dev/cpu/{}/msr", cpu_id);
        let mut file = fs::File::open(&path)
            .map_err(|e| Error::ReadFailed(format!("open {}: {}", path, e)))?;
        Self::read_msr_file_u64(&mut file, msr)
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
        let mut samples = Vec::with_capacity(domains.len());

        for (idx, domain) in domains.iter_mut().enumerate() {
            let energy_uj = read_energy_uj(&domain.energy_uj_path)?;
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
                kind: domain.kind.clone(),
                model: domain.model.clone(),
                watts: watts.max(0.0),
            });
        }

        Ok(samples)
    }

    fn read_msr(&self) -> Result<Vec<PowerSample>, Error> {
        let mut domains = self.msr_domains.lock().unwrap();
        let mut samples = Vec::with_capacity(domains.len());

        for domain in domains.iter_mut() {
            let energy_raw = Self::read_msr_file_u64(&mut domain.file, MSR_PKG_ENERGY_STATUS)?;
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
                kind: domain.kind.clone(),
                model: domain.model.clone(),
                watts: watts.max(0.0),
            });
        }

        Ok(samples)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_rapl_wrap_around_calculation() {
        let max_range = 1_000_000_000; // 1000 Joules in microjoules

        // Normal case
        let last_energy = 500_000_000;
        let current_energy = 600_000_000;
        let delta = if current_energy >= last_energy {
            current_energy - last_energy
        } else if max_range > 0 {
            current_energy + max_range - last_energy
        } else {
            0
        };
        assert_eq!(delta, 100_000_000);

        // Wrap case
        let last_energy = 950_000_000;
        let current_energy = 50_000_000;
        let delta = if current_energy >= last_energy {
            current_energy - last_energy
        } else if max_range > 0 {
            current_energy + max_range - last_energy
        } else {
            0
        };
        assert_eq!(delta, 100_000_000);

        // Unknown max range case (should skip/return 0)
        let max_range = 0;
        let last_energy = 950_000_000;
        let current_energy = 50_000_000;
        let delta = if current_energy >= last_energy {
            current_energy - last_energy
        } else if max_range > 0 {
            current_energy + max_range - last_energy
        } else {
            0
        };
        assert_eq!(delta, 0);
    }

    #[test]
    fn test_msr_wrap_around_calculation() {
        // Normal case
        let last_energy: u64 = 100;
        let current_energy: u64 = 200;
        let delta = (current_energy as u32).wrapping_sub(last_energy as u32) as u64;
        assert_eq!(delta, 100);

        // Wrap case
        let last_energy: u64 = 0xFFFFFFF0;
        let current_energy: u64 = 0x00000010;
        let delta = (current_energy as u32).wrapping_sub(last_energy as u32) as u64;
        assert_eq!(delta, 0x20);
    }
}
