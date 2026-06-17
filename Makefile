.PHONY: help build release release-no-gpu test test-integration test-all lint fmt clean run pre-commit install install-bin install-linux-service uninstall uninstall-bin uninstall-linux-service

help:
	@echo "Usage: make <target>"
	@echo ""
	@echo "  build              Debug build (includes NVIDIA NVML by default)"
	@echo "  release            Optimised build (includes NVIDIA NVML by default)"
	@echo "  release-no-gpu     Optimised build without NVML (smaller binary)"
	@echo "  install            Build (if needed) and install binary to $(PREFIX)/bin"
	@echo "  install-linux-service  Install and enable systemd unit (Linux, requires install)"
	@echo "  uninstall          Remove installed binary from $(PREFIX)/bin"
	@echo "  uninstall-linux-service  Stop, disable, and remove systemd unit (Linux)"
	@echo "  test               Run unit tests (cargo test)"
	@echo "  test-integration   Run integration tests (requires curl)"
	@echo "  test-all           Run all tests (unit + integration)"
	@echo "  lint               Clippy (warnings as errors)"
	@echo "  fmt                rustfmt"
	@echo "  pre-commit         Run all pre-commit hooks"
	@echo "  run                Debug run (RUST_LOG=debug)"
	@echo "  clean              Remove build artifacts"

build:
	cargo build

release:
	cargo build --release

release-no-gpu:
	cargo build --release --no-default-features

test:
	cargo test

test-integration:
	@echo "Running integration tests against a running daemon..."
	@echo "Default: 127.0.0.1:8080 (override with POWER_DAEMON_ADDR)"
	cd tests && ./integration_test.sh

test-python:
	@echo "Testing Python client..."
	cd python_client && python3 -m py_compile power_client.py
	@echo "Python client syntax OK"
	@echo "Run 'pip install -e python_client/' to install"

test-all: test test-integration
	@echo "All tests complete!"

lint:
	cargo clippy --all-targets -- -D warnings

fmt:
	cargo fmt --all

pre-commit:
	pre-commit run --all-files

run:
	RUST_LOG=debug cargo run

BINARY ?= target/release/warpt-power-daemon
PREFIX ?= /usr/local

install:
ifeq ($(BINARY),target/release/warpt-power-daemon)
	$(MAKE) release
endif
	sudo $(MAKE) install-bin BINARY='$(BINARY)'

install-bin:
	install -m 755 '$(BINARY)' '$(PREFIX)/bin/warpt-power-daemon'

install-linux-service:
	sudo $(MAKE) _install-linux-service

_install-linux-service:
	id -u warpt-power-daemon >/dev/null 2>&1 || useradd --system --no-create-home --shell /usr/sbin/nologin warpt-power-daemon
	getent group powercap >/dev/null || groupadd powercap
	usermod -aG powercap warpt-power-daemon
	install -m 644 extras/warpt-power-daemon.service /etc/systemd/system/warpt-power-daemon.service
	systemctl daemon-reload
	systemctl enable --now warpt-power-daemon

uninstall:
	sudo $(MAKE) uninstall-bin

uninstall-bin:
	rm -f '$(PREFIX)/bin/warpt-power-daemon'

uninstall-linux-service:
	sudo $(MAKE) _uninstall-linux-service

_uninstall-linux-service:
	systemctl disable --now warpt-power-daemon 2>/dev/null || true
	rm -f /etc/systemd/system/warpt-power-daemon.service
	systemctl daemon-reload
	id -u warpt-power-daemon >/dev/null 2>&1 && userdel warpt-power-daemon || true

clean:
	cargo clean
