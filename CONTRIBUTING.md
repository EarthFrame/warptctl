# Contributing to Warpt Power

## Development environment

**Requirements:**

- Rust (stable), including `rustfmt` and `clippy`
- Python 3.10 or later
- `curl` and `jq` (integration tests)

Clone the repository and install hooks:

```sh
git clone https://github.com/EarthFrame/warpt-daemon.git
cd warpt-daemon
pip install -r requirements-dev.txt
pre-commit install
pre-commit install --hook-type commit-msg
```

The `commit-msg` hook strips `Co-authored-by: Cursor <cursoragent@cursor.com>` if Cursor Agent adds it when creating commits. You can also disable **Cursor Settings → Agents → Attribution → Commit Attribution**.

## Running tests

The CI pipeline runs the following on every pull request:

```sh
make fmt
make lint
make test
make test-python
make aggregator-test
```

Integration tests require a running daemon instance:

```sh
POWER_DAEMON_TEST_MODE=true cargo run -p warptctl -- daemon &
make test-integration
```

Aggregator service tests (join, ingest, SQL rollups, admin fleet API):

```sh
cd aggregator
pip install -e ".[dev]"
pytest -v
```

See [deploy/FLEET-INTEGRATION.md](deploy/FLEET-INTEGRATION.md) for manual end-to-end checks.

To run all pre-commit hooks:

```sh
pre-commit run --all-files
```

## Submitting changes

1. Fork the repository and create a feature branch from `main`.
2. Limit each pull request to a single logical change.
3. Ensure `make fmt`, `make lint`, `make test`, and `make aggregator-test` pass before opening the PR.
4. Update documentation for any user-visible change.
5. Describe the motivation and approach in the pull request body.

## Releases

Release binaries and compliance artifacts are produced when a maintainer pushes a version tag (for example, `v0.2.0`). See [`.github/workflows/README.md`](.github/workflows/README.md) for details. Releases automatically include:
- Cross-platform release binaries and `.deb` packages
- Cryptographic checksums (`SHA256SUMS`)
- Machine-readable Software Bill of Materials in **SPDX 2.3** and **CycloneDX 1.5** formats (generated via `make sbom`)

## Reporting issues

Open a [GitHub issue](https://github.com/EarthFrame/warpt-daemon/issues) for bug reports, feature requests, or design questions.
