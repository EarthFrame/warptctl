# Continuous integration

## Workflows

| Workflow | Trigger | Description |
|----------|---------|-------------|
| CI | Push to `main`, `master`, or `kimi/*`; pull requests to `main` or `master` | Lint, test, and build release binaries |
| Release | Version tags matching `v*` | Same validation, then publish a GitHub Release |
| Check | Invoked by CI and Release | `rustfmt`, Clippy, unit tests, and Python checks (Ubuntu) |
| Build binaries | Runs after Check succeeds | Release builds for Linux, macOS, and Windows |

## Pipeline design

The Check job runs first on a single Ubuntu runner. Build jobs for macOS and Windows start only after Check passes, which limits CI cost on failed commits. Concurrent runs on the same branch are cancelled when a newer commit is pushed.

On Linux, integration tests execute against the musl release binary rather than `cargo run`.

## Release artifacts

| Artifact | Target |
|----------|--------|
| `warpt-power-daemon-linux-amd64` | `x86_64-unknown-linux-musl` |
| `warpt-power-daemon-macos-arm64` | `aarch64-apple-darwin` |
| `warpt-power-daemon-macos-amd64` | `x86_64-apple-darwin` |
| `warpt-power-daemon-windows-amd64.exe` | `x86_64-pc-windows-msvc` |

Release artifacts include NVIDIA NVML support (loaded from the host driver at runtime). On machines without an NVIDIA GPU or driver, NVML is skipped at startup with an informational log line.

## Creating a release

```sh
git tag -a v0.1.0 -m "v0.1.0"
git push origin v0.1.0
```

The Release workflow attaches all platform binaries, the Debian `.deb` package, and a `SHA256SUMS` file to the GitHub Release.

## Local validation

```sh
pip install -r requirements-dev.txt
pre-commit install
pre-commit run --all-files

make lint
make test
make test-integration
cd aggregator && pip install -e ".[dev]" && pytest -v
```
