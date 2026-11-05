# Warpt Power Tray

Cross-platform menu bar / system tray companion for [warpt-power-daemon](../README.md). Shows live power draw in the tray and a click-to-open breakdown panel.

## Features

- **Local mode** — polls the daemon on this machine (`GET /public/v1/warpt/power/metrics`)
- **Fleet mode** — polls a fleet aggregator (`GET /api/v1/aggregate/now`)
- Live tray label (e.g. `142 W` or `1.2 kW`)
- Component breakdown: CPU, GPUs, energy since reset, estimated cost
- Settings window for URLs, API token, poll interval, and electricity rate
- **First-run wizard** — choose local vs fleet mode on first launch (stored in app localStorage)
- EarthFrame-branded UI ([`design/`](../design/) tokens and logo in popover header)

## Prerequisites

- [Node.js](https://nodejs.org/) 18+
- Rust **1.88+** (see [`rust-toolchain.toml`](rust-toolchain.toml); installed automatically via `rustup`)
- warpt-power-daemon running locally for local mode (default `http://127.0.0.1:8088` after [install.sh](../scripts/install.sh) or `make release`)

**Linux:** some desktop environments need AppIndicator support:

```sh
# Ubuntu / Debian
sudo apt install libayatana-appindicator3-dev
```

## Development

Start the daemon (from repo root):

```sh
POWER_DAEMON_ADDR=127.0.0.1:8088 ./target/release/warpt-power-daemon
```

Run the tray app:

```sh
cd tray
npm install
npm run tauri dev
```

Or from the repo root:

```sh
make tray-dev
```

## Build release binary

```sh
make tray-release
```

Artifacts are under `tray/src-tauri/target/release/`.

## Usage

| Action | Result |
|--------|--------|
| Left-click tray | Toggle power popover |
| Right-click tray | Menu: switch mode, settings, open docs, quit |

## Configuration

**Tray** settings (mode, aggregator URL for fleet view) are stored at `~/.config/warpt-tray/config.toml` (platform config dir via Tauri):

```toml
mode = "local"
daemon_url = "http://127.0.0.1:8088"
aggregator_url = "http://127.0.0.1:8090"
aggregator_token = ""
poll_interval_secs = 2
electricity_rate = 0.12
```

**Daemon / fleet push** settings are separate: `/etc/warpt/config.toml` on the machine running warpt-power-daemon (see root [README.md](../README.md) and [deploy/FLEET-ONBOARDING.md](../deploy/FLEET-ONBOARDING.md)).

Fleet mode enforces a minimum poll interval of 30 seconds. Use the aggregator **API token** in tray settings (`AGGREGATOR_API_TOKEN` for read-only queries or `AGGREGATOR_ADMIN_TOKEN`, not enrollment tokens).

## Environment variables

The tray app reads settings from the config file. For local development you can also point the daemon at a non-default address before starting it (`POWER_DAEMON_ADDR`).
