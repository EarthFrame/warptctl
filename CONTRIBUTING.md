# Contributing to warpt-power-daemon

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
```

Integration tests require a running daemon instance:

```sh
POWER_DAEMON_TEST_MODE=true cargo run &
make test-integration
```

Aggregator service tests:

```sh
pip install -e "deploy/aggregator/app/[dev]"
pytest -v --rootdir=deploy/aggregator/app deploy/aggregator/app/tests
```

To run all pre-commit hooks:

```sh
pre-commit run --all-files
```

## Submitting changes

1. Fork the repository and create a feature branch from `main`.
2. Limit each pull request to a single logical change.
3. Ensure `make fmt`, `make lint`, and `make test` pass before opening the PR.
4. Update documentation for any user-visible change.
5. Describe the motivation and approach in the pull request body.

## Releases

Release binaries are produced when a maintainer pushes a version tag (for example, `v0.1.0`). See [`.github/workflows/README.md`](.github/workflows/README.md) for details.

## Reporting issues

Open a [GitHub issue](https://github.com/EarthFrame/warpt-daemon/issues) for bug reports, feature requests, or design questions.
