# GitHub Actions

## Workflows

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| **CI** | Push to `main`/`master`/`kimi/*`, PRs to `main`/`master` | Regression + static binaries |
| **Release** | Version tags `v*` (e.g. `v0.1.0`) | Same checks, publish GitHub Release |
| **Check** | Called by CI / Release | Fast fail-fast gate (fmt, clippy, tests) |
| **Build binaries** | Called after Check passes | musl Linux + macOS + Windows builds |

## Fail-fast design

1. **Check** runs first on a single `ubuntu-latest` runner (~few minutes).
2. **Build** runs only if Check passes — no wasted macOS/Windows minutes on broken code.
3. **Concurrency** cancels superseded runs on the same branch/PR.
4. Linux integration tests run against the **musl release binary**, not `cargo run`.

## Binaries

| Artifact | Target | Notes |
|----------|--------|-------|
| `power-daemon-linux-amd64` | `x86_64-unknown-linux-musl` | Static musl binary |
| `power-daemon-macos-arm64` | `aarch64-apple-darwin` | Apple Silicon |
| `power-daemon-macos-amd64` | `x86_64-apple-darwin` | Intel Mac |
| `power-daemon-windows-amd64.exe` | `x86_64-pc-windows-msvc` | Windows |

GPU (NVML) support is not included in CI artifacts — build with `make release-nvidia` locally.

## Cut a release

```sh
git tag -a v0.1.0 -m "v0.1.0"
git push origin v0.1.0
```

The Release workflow uploads all binaries and `SHA256SUMS` to a GitHub Release.

## Local parity

```sh
make lint          # fmt + clippy (same as Check)
make test          # unit tests
make test-integration   # requires running daemon
cd deploy/aggregator/app && pip install -e ".[dev]" && pytest -v
```
