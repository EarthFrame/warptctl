.PHONY: help build release release-nvidia test lint fmt clean run

help:
	@echo "Usage: make <target>"
	@echo ""
	@echo "  build           Debug build"
	@echo "  release         Optimised build"
	@echo "  release-nvidia  Optimised build with NVIDIA GPU support"
	@echo "  test            Run tests"
	@echo "  lint            Clippy (warnings as errors)"
	@echo "  fmt             rustfmt"
	@echo "  run             Debug run (RUST_LOG=debug)"
	@echo "  clean           Remove build artifacts"

build:
	cargo build

release:
	cargo build --release

release-nvidia:
	cargo build --release --features nvidia

test:
	cargo test

lint:
	cargo clippy --all-targets -- -D warnings

fmt:
	cargo fmt

run:
	RUST_LOG=debug cargo run

clean:
	cargo clean
