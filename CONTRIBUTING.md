# Contributing to Warpt Power

## Development Environment

**Requirements:**

- Rust (stable) with `rustfmt` and `clippy`
- Python 3.10 or later (CI runs Python 3.12)
- `curl`, `jq`, and `bc` (for integration tests)
- Node.js / npm (only required for `warpt-tray`)

Clone the repository and install development dependencies and Git hooks:

```sh
git clone https://github.com/EarthFrame/warpt-daemon.git
cd warpt-daemon
pip install -r requirements-dev.txt
pre-commit install
pre-commit install --hook-type commit-msg
```

The `commit-msg` hook strips `Co-authored-by: Cursor <cursoragent@cursor.com>` if added automatically. You can also disable **Cursor Settings → Agents → Attribution → Commit Attribution**.

## Running Checks & Tests

CI runs the following checks on every pull request:

```sh
make fmt               # Format Rust code (CI runs: cargo fmt --all -- --check)
make lint              # Clippy lints (-D warnings)
make test              # Rust unit tests (warptctl)
make test-python       # Python client syntax check
make aggregator-test   # Aggregator pytest suite
```

### Integration Tests

Integration tests require a running `warptctl` daemon in test mode:

```sh
POWER_DAEMON_TEST_MODE=true cargo run -p warptctl -- daemon &
make test-integration
```

You can also run all unit, integration, and aggregator tests together with `make test-all` (while the test daemon is running).

### Aggregator Tests

To run the aggregator test suite directly:

```sh
cd aggregator
pip install -e ".[dev]"
pytest -v
```

See [`aggregator/README.md`](aggregator/README.md) for aggregator setup and [`deploy/FLEET-INTEGRATION.md`](deploy/FLEET-INTEGRATION.md) for manual end-to-end fleet checks.

### Pre-Commit Hooks

Run all configured hooks across the repository:

```sh
pre-commit run --all-files
```

## Submitting Changes

1. Fork the repository and create a feature branch from `main`.
2. Keep each pull request focused on a single logical change.
3. Verify `make fmt`, `make lint`, `make test`, and `make aggregator-test` pass before opening a PR.
4. Update documentation for any user-visible changes.
5. Describe the motivation and approach in the pull request description.

## Releases

Release artifacts are built automatically when a maintainer pushes a version tag (e.g., `v0.2.0`). See [`.github/workflows/README.md`](.github/workflows/README.md) for details. Releases include:

- Cross-platform binaries and `.deb` packages (`make deb`)
- Cryptographic checksums (`SHA256SUMS.txt`)
- Machine-readable SBOMs in **SPDX 2.3** and **CycloneDX 1.5** formats (`make sbom`)

## Reporting Issues

Open a [GitHub issue](https://github.com/EarthFrame/warpt-daemon/issues) for bug reports, feature requests, or design questions.
