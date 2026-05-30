//! Intel/AMD RAPL (Running Average Power Limit) reader.
//!
//! Reads energy counters from /sys/class/powercap/ and computes power
//! as ΔEnergy / ΔTime. Works on Intel and AMD x86 Linux systems.

use crate::reader::{Error, PowerReader, PowerSample};
use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

struct Domain {
    path: PathBuf,
    last_energy_uj: u64,
    last_read: Instant,
}

pub struct RaplReader {
    domains: Mutex<Vec<Domain>>,
}

impl RaplReader {
    pub fn new() -> Result<Self, Error> {
        let base = std::path::Path::new("/sys/class/powercap");
        if !base.exists() {
            return Err(Error::NotAvailable("no /sys/class/powercap".into()));
        }

        let mut domains = Vec::new();
        for entry in fs::read_dir(base).map_err(|e| Error::NotAvailable(e.to_string()))?.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            // Top-level package domains only (no sub-domains like intel-rapl:0:0)
            if (name.starts_with("intel-rapl:") || name.starts_with("amd-rapl:"))
                && name.chars().filter(|&c| c == ':').count() == 1
            {
                let energy_path = path.join("energy_uj");
                let initial = read_energy_uj(&energy_path)?;
                domains.push(Domain {
                    path,
                    last_energy_uj: initial,
                    last_read: Instant::now(),
                });
            }
        }

        if domains.is_empty() {
            return Err(Error::NotAvailable("no RAPL domains found".into()));
        }

        tracing::info!("RAPL: found {} domain(s)", domains.len());
        Ok(Self { domains: Mutex::new(domains) })
    }
}

fn read_energy_uj(path: &std::path::Path) -> Result<u64, Error> {
    fs::read_to_string(path)
        .map_err(|e| Error::ReadFailed(format!("{}: {}", path.display(), e)))?
        .trim()
        .parse()
        .map_err(|e| Error::ReadFailed(format!("parse: {}", e)))
}

impl PowerReader for RaplReader {
    fn name(&self) -> &str { "rapl" }
    fn description(&self) -> &str { "Intel/AMD RAPL energy counters" }

    fn is_available(&self) -> bool {
        std::path::Path::new("/sys/class/powercap").exists()
    }

    fn read(&self) -> Result<Vec<PowerSample>, Error> {
        let mut domains = self.domains.lock().unwrap();
        let mut samples = Vec::new();

        for (idx, domain) in domains.iter_mut().enumerate() {
            let energy_path = domain.path.join("energy_uj");
            let energy_uj = read_energy_uj(&energy_path)?;
            let elapsed = domain.last_read.elapsed();

            // Need at least one prior reading to compute delta
            let watts = if elapsed > Duration::from_millis(100) {
                let delta = energy_uj.wrapping_sub(domain.last_energy_uj) as f64;
                (delta / 1e6) / elapsed.as_secs_f64()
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
}
