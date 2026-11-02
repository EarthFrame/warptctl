# Continuous Integration & Release (CI/CD)

The workflow setup mirrors the unified pipeline architecture in `mar`:

```
test (Ubuntu 22.04 / Ubuntu 24.04 / macOS)
  └──► dist (Linux x86_64 musl, Linux ARM64 musl, macOS arm64/amd64, Windows amd64)
        └──► integration-test (against Linux x86_64 musl release binary)
              └──► release (v* tag pushes only)
```

## Workflows

| Workflow | Trigger | Description |
|----------|---------|-------------|
| `ci.yml` (`CI/CD`) | Push to `main`/`master`, `v*` tags, PRs to `main`/`master`, `workflow_dispatch`, or `workflow_call` | Full pipeline: test matrix, distribution builds, integration test gate, and automated GitHub Release on tags. |
| `trigger.yml` (`PR Comment Trigger`) | Issue/PR comment created | Security gate for PR comments. Evaluates commenters against `.github/ci-approvers` and executes `run tests` or `cancel ci`. |

## Pipeline Design

1. **Test Matrix (`test`)**:
   - Runs unit tests and Python test suites across `ubuntu-22.04`, `ubuntu-24.04`, and `macos-latest`.
   - Checks code formatting (`rustfmt`) and lints (`clippy -D warnings`).
   - Uses `fail-fast: true` to prevent resource waste if unit tests fail.

2. **Distribution Matrix (`dist`)**:
   - Only runs after all test matrix entries succeed.
   - Builds clean static and native release binaries:
     - Linux x86_64 musl (`warptctl-linux-amd64`)
     - Linux ARM64 musl via `cross` (`warptctl-linux-arm64`)
     - macOS ARM64 (`warptctl-macos-arm64`)
     - macOS Intel x86_64 (`warptctl-macos-amd64`)
     - Windows x86_64 MSVC (`warptctl-windows-amd64.exe`)
   - Packages Debian package (`.deb`) and generates CycloneDX 1.5 & SPDX 2.3 SBOMs.
   - Maintains compatibility copies/symlinks for `powermeasure`.

3. **Integration Test Gate (`integration-test`)**:
   - Downloads the compiled `warptctl-linux-amd64` musl artifact.
   - Bootstraps the daemon in mock test mode and runs the full test suite (`tests/integration_test.sh`).
   - Ensures only verified binaries can be published to releases.

4. **Release (`release`)**:
   - Only triggers on version tags (`v*`).
   - Merges all platform artifacts and generates `SHA256SUMS.txt`.
   - Creates/publishes the GitHub Release via `softprops/action-gh-release@v2`.
   - Automatically computes the release source tarball SHA256 and updates `deploy/homebrew/warptctl.rb`.

## PR Comment Commands

Authorized users listed in `.github/ci-approvers` can trigger and control CI on pull requests by commenting:
- `run tests` — Trigger the CI pipeline on the PR head commit.
- `cancel ci` or `stop ci` — Cancel any in-progress CI runs for the PR head commit.

## Creating a Release

```sh
git tag -a v0.2.0 -m "v0.2.0"
git push origin v0.2.0
```
