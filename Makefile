.PHONY: help build release release-static release-no-gpu test test-integration test-all lint fmt clean run pre-commit install install-bin install-linux-service uninstall uninstall-bin uninstall-linux-service tray-dev tray-release deb deb-warptctl deb-aggregator bump-version aggregator-dev aggregator-test sbom

help:
	@echo "Usage: make <target>"
	@echo ""
	@echo "Node toolchain (Rust):"
	@echo "  build              Debug build of warptctl"
	@echo "  release            Optimised build of warptctl (daemon + CLI + measure)"
	@echo "  release-static     Statically linked Linux binary (musl)"
	@echo "  release-no-gpu     Optimised build without NVML (smaller binary)"
	@echo "  install            Build and install warptctl + symlinks to $(PREFIX)/bin"
	@echo "  install-linux-service  Install and enable systemd unit (Linux)"
	@echo "  deb                Build all Debian packages (node client + aggregator)"
	@echo "  deb-warptctl       Build node client Debian package (dist/warptctl_*.deb)"
	@echo "  deb-aggregator     Build aggregator Debian package (dist/warpt-aggregator_*.deb)"
	@echo "  sbom               Generate Software Bill of Materials (SPDX 2.3 & CycloneDX 1.5)"
	@echo "  run                Run daemon in debug mode (RUST_LOG=debug)"
	@echo "  test               Run unit tests (cargo test)"
	@echo "  test-integration   Run integration tests (requires running daemon)"
	@echo "  lint               Clippy check"
	@echo "  fmt                rustfmt"
	@echo ""
	@echo "Tray companion (Desktop):"
	@echo "  tray-dev           Run warpt-tray menu bar app (development)"
	@echo "  tray-release       Build warpt-tray release binary"
	@echo ""
	@echo "Fleet aggregator (Python):"
	@echo "  aggregator-dev     Run fleet aggregator locally on port 8000"
	@echo "  aggregator-test    Run aggregator pytest suite"

build:
	CARGO_TARGET_DIR=./target cargo build -p warptctl

release:
	CARGO_TARGET_DIR=./target cargo build --release -p warptctl

release-static:
	CARGO_TARGET_DIR=./target cargo build --release --target x86_64-unknown-linux-musl -p warptctl

release-no-gpu:
	CARGO_TARGET_DIR=./target cargo build --release -p warptctl --no-default-features

test:
	CARGO_TARGET_DIR=./target cargo test -p warptctl

test-integration:
	@echo "Running integration tests against a running daemon..."
	@echo "Default: 127.0.0.1:8088 (override with POWER_DAEMON_ADDR)"
	cd tests && ./integration_test.sh

test-python:
	@echo "Testing Python client..."
	cd client && python3 -m py_compile power_client.py
	@echo "Python client syntax OK"
	@echo "Run 'pip install -e client/' to install"

aggregator-dev:
	cd aggregator && pip install -e ".[dev]" && warpt-aggregator

aggregator-test:
	cd aggregator && PYTHONPATH=. pytest tests/ -v

test-all: test test-integration aggregator-test
	@echo "All tests complete!"

sbom:
	@mkdir -p dist
	@if command -v cargo-cyclonedx >/dev/null 2>&1; then \
		echo "Generating official Rust CycloneDX SBOM via cargo-cyclonedx..."; \
		cargo cyclonedx -p warptctl --format json --spec-version 1.5 --output-pattern dist/warptctl.cdx.json 2>/dev/null || true; \
	fi
	@echo "Generating comprehensive multi-language SBOMs (SPDX 2.3 & CycloneDX 1.5)..."
	@python3 scripts/generate_sbom.py --out-dir dist --version "$(VERSION)"
	@echo ""
	@echo "Generated SBOM artifacts in dist/:"
	@ls -lh dist/*.json 2>/dev/null || true

lint:
	CARGO_TARGET_DIR=./target cargo clippy -p warptctl -- -D warnings

fmt:
	cargo fmt --all

pre-commit:
	pre-commit run --all-files

run:
	RUST_LOG=debug CARGO_TARGET_DIR=./target cargo run -p warptctl --bin warptctl -- daemon

BINARY ?= target/release/warptctl
PREFIX ?= /usr/local
DAEMON_BIN ?= $(PREFIX)/bin/warpt-power-daemon
SYSTEMD_UNIT ?= /etc/systemd/system/warpt-power-daemon.service
POWER_DAEMON_ADDR ?= 127.0.0.1:8088
HEALTH_URL ?= http://$(POWER_DAEMON_ADDR)/public/v1/warpt/healthz

install:
ifeq ($(DESTDIR),)
ifeq ($(BINARY),target/release/warptctl)
	$(MAKE) release
endif
	sudo $(MAKE) install-bin BINARY='$(BINARY)'
else
	install -d $(DESTDIR)$(PREFIX)/bin
	install -m 755 '$(BINARY)' '$(DESTDIR)$(PREFIX)/bin/warptctl'
	ln -sf warptctl '$(DESTDIR)$(PREFIX)/bin/warpt-power-daemon'
	ln -sf warptctl '$(DESTDIR)$(PREFIX)/bin/powermeasure'
	ln -sf warptctl '$(DESTDIR)$(PREFIX)/bin/power-client'
endif

install-bin:
	install -m 755 '$(BINARY)' '$(PREFIX)/bin/warptctl'
	ln -sf warptctl '$(PREFIX)/bin/warpt-power-daemon'
	ln -sf warptctl '$(PREFIX)/bin/powermeasure'
	ln -sf warptctl '$(PREFIX)/bin/power-client'

install-linux-service:
	sudo $(MAKE) _install-linux-service

_install-linux-service:
	getent group warpt-power-daemon >/dev/null 2>&1 || groupadd --system warpt-power-daemon 2>/dev/null || true
	id -u warpt-power-daemon >/dev/null 2>&1 || useradd --system -g warpt-power-daemon --no-create-home --shell /usr/sbin/nologin warpt-power-daemon 2>/dev/null || useradd --system --no-create-home --shell /usr/sbin/nologin warpt-power-daemon 2>/dev/null || true
	getent group powercap >/dev/null || groupadd --system powercap 2>/dev/null || true
	usermod -aG powercap warpt-power-daemon 2>/dev/null || true
	install -m 644 deploy/systemd/warptctl.service /etc/systemd/system/warptctl.service
	systemctl daemon-reload
	systemctl enable --now warptctl

uninstall:
	sudo $(MAKE) uninstall-bin

uninstall-bin:
	rm -f '$(PREFIX)/bin/warptctl' '$(PREFIX)/bin/warpt-power-daemon' '$(PREFIX)/bin/powermeasure' '$(PREFIX)/bin/power-client'

uninstall-linux-service:
	sudo $(MAKE) _uninstall-linux-service

_uninstall-linux-service:
	systemctl disable --now warptctl 2>/dev/null || true
	rm -f /etc/systemd/system/warptctl.service
	systemctl daemon-reload
	id -u warpt-power-daemon >/dev/null 2>&1 && userdel warpt-power-daemon || true

tray-dev:
	cd tray && npm install && npm run tauri dev

tray-release:
	cd tray && npm install && npm run tauri build

# Packaging & Versioning
PROJECT_NAME ?= warptctl
VERSION_FILE ?= VERSION
VERSION ?= $(shell cat $(VERSION_FILE) 2>/dev/null || echo "0.2.0")
VERSION_RELEASE ?= 1
PKG_VERSION = $(VERSION)-$(VERSION_RELEASE)
DIST_DIR ?= dist

deb: deb-warptctl deb-aggregator

deb-warptctl: release
	@echo "Building Debian package v$(PKG_VERSION) for warptctl..."
	@mkdir -p $(DIST_DIR)
	@mkdir -p $(PROJECT_NAME)-$(PKG_VERSION)/usr/bin
	@mkdir -p $(PROJECT_NAME)-$(PKG_VERSION)/lib/systemd/system
	@mkdir -p $(PROJECT_NAME)-$(PKG_VERSION)/DEBIAN
	@cp $(BINARY) $(PROJECT_NAME)-$(PKG_VERSION)/usr/bin/warptctl
	@ln -sf warptctl $(PROJECT_NAME)-$(PKG_VERSION)/usr/bin/warpt-power-daemon
	@ln -sf warptctl $(PROJECT_NAME)-$(PKG_VERSION)/usr/bin/powermeasure
	@ln -sf warptctl $(PROJECT_NAME)-$(PKG_VERSION)/usr/bin/power-client
	@cp deploy/systemd/warptctl.service $(PROJECT_NAME)-$(PKG_VERSION)/lib/systemd/system/warptctl.service
	@sed -e "s/__VERSION__/$(PKG_VERSION)/g" -e "s/__ARCH__/$$(dpkg --print-architecture 2>/dev/null || echo amd64)/g" debian/warptctl.control > $(PROJECT_NAME)-$(PKG_VERSION)/DEBIAN/control
	@cp debian/warptctl.postinst $(PROJECT_NAME)-$(PKG_VERSION)/DEBIAN/postinst
	@cp debian/warptctl.postrm $(PROJECT_NAME)-$(PKG_VERSION)/DEBIAN/postrm
	@chmod 755 $(PROJECT_NAME)-$(PKG_VERSION)/DEBIAN/postinst $(PROJECT_NAME)-$(PKG_VERSION)/DEBIAN/postrm
	@dpkg-deb --build $(PROJECT_NAME)-$(PKG_VERSION) $(DIST_DIR)/$(PROJECT_NAME)_$(PKG_VERSION)_$$(dpkg --print-architecture 2>/dev/null || echo amd64).deb
	@rm -rf $(PROJECT_NAME)-$(PKG_VERSION)
	@echo "Built: $(DIST_DIR)/$(PROJECT_NAME)_$(PKG_VERSION)_$$(dpkg --print-architecture 2>/dev/null || echo amd64).deb"

deb-aggregator:
	@echo "Building Debian package v$(PKG_VERSION) for warpt-aggregator..."
	@mkdir -p $(DIST_DIR)
	@mkdir -p warpt-aggregator-$(PKG_VERSION)/usr/lib/warpt-aggregator
	@mkdir -p warpt-aggregator-$(PKG_VERSION)/lib/systemd/system
	@mkdir -p warpt-aggregator-$(PKG_VERSION)/DEBIAN
	@cp -r aggregator/aggregator aggregator/pyproject.toml warpt-aggregator-$(PKG_VERSION)/usr/lib/warpt-aggregator/
	@cp debian/warpt-aggregator.service warpt-aggregator-$(PKG_VERSION)/lib/systemd/system/warpt-aggregator.service
	@sed -e "s/__VERSION__/$(PKG_VERSION)/g" debian/warpt-aggregator.control > warpt-aggregator-$(PKG_VERSION)/DEBIAN/control
	@cp debian/warpt-aggregator.postinst warpt-aggregator-$(PKG_VERSION)/DEBIAN/postinst
	@cp debian/warpt-aggregator.postrm warpt-aggregator-$(PKG_VERSION)/DEBIAN/postrm
	@chmod 755 warpt-aggregator-$(PKG_VERSION)/DEBIAN/postinst warpt-aggregator-$(PKG_VERSION)/DEBIAN/postrm
	@dpkg-deb --build warpt-aggregator-$(PKG_VERSION) $(DIST_DIR)/warpt-aggregator_$(PKG_VERSION)_all.deb
	@rm -rf warpt-aggregator-$(PKG_VERSION)
	@echo "Built: $(DIST_DIR)/warpt-aggregator_$(PKG_VERSION)_all.deb"

bump-version:
	@if [ -z "$(TO)" ]; then echo "Error: specify TO=X.Y.Z (e.g. make bump-version TO=0.2.0)"; exit 1; fi
	@./scripts/bump_version.sh $(TO)

clean:
	rm -rf $(DIST_DIR) $(PROJECT_NAME)-* warpt-aggregator-* 2>/dev/null || true
	cargo clean
