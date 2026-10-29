//! Cross-platform system information and hardware topology detection.

use std::sync::OnceLock;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

static SYSTEM: OnceLock<System> = OnceLock::new();

fn get_system() -> &'static System {
    SYSTEM.get_or_init(|| {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        sys.refresh_all();
        sys
    })
}

/// Returns the number of logical CPUs (threads) available on the system.
pub fn logical_cpu_count() -> usize {
    get_system().cpus().len()
}

/// Returns the number of physical cores available on the system.
/// Fallback to logical count if physical count cannot be determined.
#[allow(dead_code)]
pub fn physical_core_count() -> usize {
    get_system()
        .physical_core_count()
        .unwrap_or_else(logical_cpu_count)
}

/// Returns total system RAM in bytes.
pub fn total_memory_bytes() -> u64 {
    get_system().total_memory()
}

/// Returns the physical package (socket) ID for a given logical CPU index.
///
/// On Linux, this reads from sysfs. On other platforms, it currently returns
/// the cpu_id itself as a fallback (treating each CPU as its own package).
pub fn physical_package_id(cpu_id: usize) -> u32 {
    #[cfg(target_os = "linux")]
    {
        let path = format!(
            "/sys/devices/system/cpu/cpu{}/topology/physical_package_id",
            cpu_id
        );
        if let Ok(content) = std::fs::read_to_string(path) {
            if let Ok(id) = content.trim().parse::<u32>() {
                return id;
            }
        }
    }

    // Fallback: use cpu_id to keep it unique if we can't determine the package
    cpu_id as u32
}

/// Returns a list of all unique physical package IDs on the system.
#[allow(dead_code)]
pub fn unique_package_ids() -> Vec<u32> {
    let mut ids = Vec::new();
    for i in 0..logical_cpu_count() {
        let id = physical_package_id(i);
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Returns the first logical CPU ID for each physical package.
/// Useful for readers that need one CPU per package (like RAPL MSRs).
pub fn first_cpu_per_package() -> Vec<usize> {
    let mut seen_packages = std::collections::HashSet::new();
    let mut first_cpus = Vec::new();

    for i in 0..logical_cpu_count() {
        let pkg_id = physical_package_id(i);
        if seen_packages.insert(pkg_id) {
            first_cpus.push(i);
        }
    }

    first_cpus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cpu_counts() {
        let logical = logical_cpu_count();
        let physical = physical_core_count();
        assert!(logical > 0);
        assert!(physical > 0);
        assert!(logical >= physical);
    }

    #[test]
    fn test_memory_count() {
        assert!(total_memory_bytes() > 0);
    }

    #[test]
    fn test_package_ids() {
        let logical = logical_cpu_count();
        let first_cpus = first_cpu_per_package();
        assert!(!first_cpus.is_empty());
        assert!(first_cpus.len() <= logical);

        // Ensure every CPU has a package ID
        for i in 0..logical {
            let _ = physical_package_id(i);
        }
    }
}
