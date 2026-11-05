.PHONY: up down restart logs ps build shell clean-data verify health status check

# Use the official up.sh script for all compose operations to ensure tailnet overlays are applied
COMPOSE = ./up.sh
API_URL = http://localhost:8090

up:
	$(COMPOSE) up -d

down:
	$(COMPOSE) down

# Restart specifically
restart:
	$(COMPOSE) restart aggregator nginx

logs:
	$(COMPOSE) logs -f

ps:
	$(COMPOSE) ps

build:
	$(COMPOSE) build aggregator

shell:
	$(COMPOSE) exec aggregator /bin/bash

clean-data:
	@echo "This will delete all persistent telemetry data."
	@read -p "Are you sure? [y/N] " ans && [ $${ans:-N} = y ]
	$(COMPOSE) down -v

# Verify that each node in nodes.yaml is reachable
verify:
	./verify-fleet.sh

# Check the aggregator's own health status
health:
	@curl -sf $(API_URL)/api/v1/public/healthz && echo "aggregator: ok" || echo "aggregator: unreachable"

# Show the current fleet power and per-node status
status:
	@curl -s $(API_URL)/api/v1/public/aggregate/now | (command -v jq >/dev/null && jq . || cat)

# Run all connectivity and health checks
check: verify health

# Local CLI administration targets (run inside the aggregator container)
token:
	$(COMPOSE) exec aggregator warpt-aggregator enrollment issue $(if $(LABEL),--label $(LABEL),) $(if $(NODE_ID),--node-id $(NODE_ID),)

tokens:
	$(COMPOSE) exec aggregator warpt-aggregator enrollment list

nodes:
	$(COMPOSE) exec aggregator warpt-aggregator node list

audit:
	$(COMPOSE) exec aggregator warpt-aggregator audit

config:
	$(COMPOSE) exec aggregator warpt-aggregator config show

