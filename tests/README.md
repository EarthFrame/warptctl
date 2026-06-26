# Integration Tests for warpt-power-daemon

This directory contains shell-based integration tests that verify the warpt-power-daemon HTTP API functionality against a running instance.

## Prerequisites

- `curl` - HTTP client
- `jq` - JSON processor
- `bc` - For numeric comparisons (optional, recommended)

Install on Ubuntu/Debian:
```bash
sudo apt-get install curl jq bc
```

Install on macOS:
```bash
brew install curl jq
```

## Running Tests

The integration tests run against an **already running** daemon. They will fail immediately if the daemon is not reachable.

### 1. Start the daemon in one terminal
```bash
# Example: run with test mode enabled to ensure sources are available
POWER_DAEMON_TEST_MODE=true cargo run
```

### 2. Run the tests in another terminal
```bash
make test-integration
```

Or directly:
```bash
cd tests
./integration_test.sh
```

### Environment Variables

- `POWER_DAEMON_ADDR` - Address of the running daemon (default: `127.0.0.1:8088`)

Example:
```bash
POWER_DAEMON_ADDR=192.168.1.10:8088 ./integration_test.sh
```

## What Tests Cover

1. **healthz endpoint** - Liveness probe returns `{"status":"ok"}`
2. **about endpoint** - Daemon metadata and verification of at least one active source
3. **metrics endpoint (JSON)** - Power readings, energy counters (J and Wh), and error tracking
4. **metrics/prometheus endpoint** - Prometheus exposition format with all required metrics
5. **docs endpoint** - Interactive Swagger UI documentation
6. **openapi.json endpoint** - OpenAPI 3.1 specification validation
7. **help endpoint** - Human-readable API documentation
8. **CORS headers** - Cross-origin request support
9. **Concurrent requests** - 20 simultaneous requests handled correctly

## Test Output

```
[INFO] Checking if daemon is awake on http://127.0.0.1:8088/public/v1/warpt...
[INFO] Daemon is awake and ready.

[INFO] Running endpoint tests...
═══════════════════════════════════════════════════════════
[INFO] Testing /healthz endpoint...
[INFO] PASS: healthz returns HTTP 200
[INFO] PASS: healthz returns valid JSON
...

═══════════════════════════════════════════════════════════
                    TEST SUMMARY
═══════════════════════════════════════════════════════════
Tests run:    35
Tests passed: 35
Tests failed: 0

All tests passed!
```
