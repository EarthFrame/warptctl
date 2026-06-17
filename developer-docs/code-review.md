# Code Review & Roadmap: warpt-power-daemon

This document tracks the evolution of the `warpt-power-daemon`, summarizing completed architectural fixes and outlining the remaining roadmap for accuracy and platform parity.

## 1. Completed Improvements

### 1.1 Accuracy & Robustness
- **RAPL Wrap-around Fix**: Correctly handles non-standard hardware counter resets using `max_energy_range_uj`, preventing massive wattage spikes.
- **CPU Topology Awareness**: Integrated `sysinfo` and created a unified `system.rs` module. The daemon now automatically detects physical packages and logical cores, eliminating double-counting on hyperthreaded systems.
- **Measurement Resilience**: The measurement loop now catches panics in hardware readers using `AssertUnwindSafe`. Errors are tracked via a new `error_count` field in the API rather than crashing the daemon.
- **RAM Power Tiering**: Implemented automatic RAM power reporting. It prioritizes real hardware metrics (RAPL DRAM domain) and falls back to a capacity-based estimate ($0.35\text{W/GB}$) using auto-detected memory size.

### 1.2 API & Developer Experience
- **OpenAPI Auto-generation**: Replaced manual JSON specs with `utoipa`. The API documentation is now derived directly from Rust types and handlers, accessible via an interactive Swagger UI at `/public/v1/warpt/power/docs`.
- **Watt-Hours Metric**: Added `watt_hours_since_reset` to all components, simplifying energy tracking for long-running workloads.
- **Privacy Controls**: Added `POWER_DAEMON_MASK_HOSTNAME` to allow masking the node's identity in shared or public monitoring environments.
- **Modernized Stack**: Upgraded to `axum` 0.8 and `tower-http` 0.6 for better performance and compatibility with the latest middleware.

---

## 2. Future Roadmap

### 2.1 Accuracy Refinements
- [ ] **Dynamic GPU Models**: Replace hardcoded idle/dynamic constants in `intelgpu.rs` with a model that adjusts based on detected device IDs or TDP labels.
- [ ] **Per-Core Mapping**: Enhance `system.rs` to map logical threads to physical cores via `thread_siblings_list`. This will enable more granular power attribution on architectures that support per-core RAPL domains.
- [ ] **Reader Logic Cleanup**: Audit `cpufreq.rs` and `intelgpu.rs` to ensure all internal logic (beyond just loop ranges) fully utilizes the dynamic counts from `system.rs`.

### 2.2 Testing & Validation
- [ ] **Regression Suite**: Implement a suite of integration tests that mock hardware sysfs/MSR interfaces to verify wrap-around and topology logic remains correct across updates.
- [ ] **Cross-Platform Validation**: Verify power reporting consistency on Windows and macOS, ensuring the `system.rs` abstractions provide accurate core counts on non-Linux platforms.

### 2.3 Architectural Polish
- [ ] **Async Hardware Access**: Investigate `io-uring` or specialized async crates for MSR/sysfs access to further reduce the overhead of the `spawn_blocking` measurement loop.
- [ ] **Configurable Smoothing**: Add an optional moving-average filter for the `watts` field to reduce noise in high-frequency sampling scenarios.
