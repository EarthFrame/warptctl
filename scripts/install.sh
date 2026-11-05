#!/usr/bin/env bash
# warptctl install script (Linux/macOS)
# Installs standalone static binary warptctl with powermeasure and power-client symlinks.
set -euo pipefail

AGGREGATOR_URL=""
ENROLLMENT_TOKEN=""
NODE_ID=""
PUSH_INTERVAL="60"
SAMPLE_MS="1000"
PUSH_PAYLOAD="summary"
PREFIX="${PREFIX:-/usr/local}"
CONFIG_DIR="/etc/warpt"
USE_SUDO=""

usage() {
  cat <<EOF
Usage: install.sh [options]

  --aggregator URL       Fleet aggregator base URL
  --enrollment-token T   Per-node enrollment token (from aggregator admin API)
  --node-id ID           Optional stable node id
  --push-interval-secs N Push interval (default 60)
  --sample-interval-ms N Local sample interval (default 1000)
  --push-payload MODE    summary|full|window (default summary)
  --prefix PATH          Install prefix (default /usr/local)
  --user                 Install config to ~/.config/warpt (no sudo for config)
  -h, --help             Show help
EOF
}

USER_PREFIX=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --aggregator) AGGREGATOR_URL="$2"; shift 2 ;;
    --enrollment-token) ENROLLMENT_TOKEN="$2"; shift 2 ;;
    --node-id) NODE_ID="$2"; shift 2 ;;
    --push-interval-secs) PUSH_INTERVAL="$2"; shift 2 ;;
    --sample-interval-ms) SAMPLE_MS="$2"; shift 2 ;;
    --push-payload) PUSH_PAYLOAD="$2"; shift 2 ;;
    --prefix) PREFIX="$2"; USER_PREFIX="1"; shift 2 ;;
    --user)
      CONFIG_DIR="$HOME/.config/warpt"
      if [[ -z "$USER_PREFIX" ]]; then
        PREFIX="$HOME/.local"
      fi
      USE_SUDO=""
      shift
      ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1"; usage; exit 1 ;;
  esac
done

ROOT="$(cd "$(dirname "$0")/.." 2>/dev/null && pwd || echo "")"
OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
case "$ARCH" in
  x86_64) ARCH="amd64" ;;
  aarch64|arm64) ARCH="arm64" ;;
esac

BINARY=""
if [[ -n "$ROOT" && -x "$ROOT/target/release/warptctl" ]]; then
  BINARY="$ROOT/target/release/warptctl"
elif [[ -n "$ROOT" && -f "$ROOT/Cargo.toml" ]]; then
  echo "Building warptctl from local source checkout..."
  (cd "$ROOT" && CARGO_TARGET_DIR=./target cargo build --release -p warptctl)
  BINARY="$ROOT/target/release/warptctl"
else
  echo "Downloading warptctl static binary for ${OS}-${ARCH}..."
  TMP_BIN="$(mktemp)"
  DOWNLOAD_URL="https://github.com/EarthFrame/warpt-daemon/releases/latest/download/warptctl-${OS}-${ARCH}"
  if curl -fsSL -o "$TMP_BIN" "$DOWNLOAD_URL"; then
    chmod 755 "$TMP_BIN"
    BINARY="$TMP_BIN"
  else
    echo "Could not download pre-built binary from $DOWNLOAD_URL" >&2
    exit 1
  fi
fi

if [[ "$CONFIG_DIR" == "/etc/warpt" ]]; then
  USE_SUDO="sudo"
fi

$USE_SUDO mkdir -p "$CONFIG_DIR"
$USE_SUDO install -d "$PREFIX/bin"
$USE_SUDO install -m 755 "$BINARY" "$PREFIX/bin/warptctl"
$USE_SUDO ln -sf warptctl "$PREFIX/bin/warpt-power-daemon"
$USE_SUDO ln -sf warptctl "$PREFIX/bin/powermeasure"
$USE_SUDO ln -sf warptctl "$PREFIX/bin/power-client"

TMP_CONFIG="$(mktemp)"
cat >"$TMP_CONFIG" <<EOF
[daemon]
addr = "127.0.0.1:8088"
sample_interval_ms = ${SAMPLE_MS}
mask_hostname = true

[fleet]
push_enabled = false
push_interval_secs = ${PUSH_INTERVAL}
push_payload = "${PUSH_PAYLOAD}"
allow_remote_policy = true
EOF

if [[ -n "$AGGREGATOR_URL" ]]; then
  echo "aggregator_url = \"${AGGREGATOR_URL}\"" >> "$TMP_CONFIG"
fi
if [[ -n "$NODE_ID" ]]; then
  echo "node_id = \"${NODE_ID}\"" >> "$TMP_CONFIG"
fi

if [[ "$CONFIG_DIR" == "/etc/warpt" ]]; then
  $USE_SUDO install -m 640 "$TMP_CONFIG" "$CONFIG_DIR/config.toml"
  $USE_SUDO chown root:warpt-power-daemon "$CONFIG_DIR/config.toml" 2>/dev/null || true
else
  install -m 600 "$TMP_CONFIG" "$CONFIG_DIR/config.toml"
fi
rm -f "$TMP_CONFIG"

# Set up and activate background service
if [[ "$OS" == "linux" && "$CONFIG_DIR" == "/etc/warpt" ]]; then
  if command -v systemctl >/dev/null 2>&1; then
    id -u warpt-power-daemon >/dev/null 2>&1 || $USE_SUDO useradd --system --no-create-home --shell /usr/sbin/nologin warpt-power-daemon || true
    getent group powercap >/dev/null 2>&1 || $USE_SUDO groupadd powercap || true
    $USE_SUDO usermod -aG powercap warpt-power-daemon 2>/dev/null || true
    $USE_SUDO chown root:warpt-power-daemon "$CONFIG_DIR/config.toml" 2>/dev/null || true
    $USE_SUDO chmod 640 "$CONFIG_DIR/config.toml" 2>/dev/null || true
    if [[ -n "$ROOT" && -f "$ROOT/deploy/systemd/warptctl.service" ]]; then
      $USE_SUDO install -m 644 "$ROOT/deploy/systemd/warptctl.service" /etc/systemd/system/warptctl.service
      $USE_SUDO systemctl daemon-reload
      $USE_SUDO systemctl enable --now warptctl
    fi
  fi
fi

# If aggregator + enrollment token passed, perform join
if [[ -n "$AGGREGATOR_URL" && -n "$ENROLLMENT_TOKEN" ]]; then
  echo "Enrolling node with fleet aggregator..."
  JOIN_ARGS=(join --aggregator "$AGGREGATOR_URL" --token "$ENROLLMENT_TOKEN")
  if [[ -n "$NODE_ID" ]]; then
    JOIN_ARGS+=(--node-id "$NODE_ID")
  fi
  $USE_SUDO "$PREFIX/bin/warptctl" "${JOIN_ARGS[@]}" || true
fi

cat <<EOF

warptctl installed successfully.

Commands available:
  warptctl status       Check current power draw and energy counters
  warptctl measure --   Measure energy consumed by a command / job
  powermeasure          (Alias) measure command energy
  power-client          (Alias) session tracking and metrics
  warptctl session      Persistent multi-step / SLURM workflow tracking
  warptctl join         Enroll with a fleet aggregator
  warptctl config       Inspect or update settings

Local REST API: http://127.0.0.1:8088/public/v1/warpt/healthz
Config file:    ${CONFIG_DIR}/config.toml

Tune settings:
  sudo warptctl config set fleet.push_interval_secs 120

Nextflow & Docker container usage:
  Mount the binary directly into task containers (no Python needed!):
  docker run -v ${PREFIX}/bin/warptctl:/bin/powermeasure:ro my-image powermeasure bwa mem ...

EOF

if [[ ":$PATH:" != *":$PREFIX/bin:"* ]]; then
  cat <<EOF
Note: $PREFIX/bin is not in your current PATH.
Add it to your shell configuration (e.g. ~/.bashrc or ~/.zshrc):
  export PATH="$PREFIX/bin:\$PATH"

EOF
fi
