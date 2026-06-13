.PHONY: help build release release-no-gpu test test-integration test-all lint fmt clean run pre-commit

help:
	@echo "Usage: make <target>"
	@echo ""
	@echo "  build              Debug build (includes NVIDIA NVML by default)"
	@echo "  release            Optimised build (includes NVIDIA NVML by default)"
	@echo "  release-no-gpu     Optimised build without NVML (smaller binary)"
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

clean:
	cargo clean
