.PHONY: help up down restart logs ps health listen reload up-public down-public env-check

COMPOSE ?= docker compose
COMPOSE_TAILNET = $(COMPOSE) -f docker-compose.yml -f docker-compose.host.yml
COMPOSE_PUBLIC = $(COMPOSE) -f docker-compose.yml -f docker-compose.cloudflare.yml

# Read bind address from .env for local health checks (override: make health BIND_ADDR=100.x.x.x)
BIND_ADDR ?= $(shell grep -E '^TAILSCALE_BIND_ADDR=' .env 2>/dev/null | cut -d= -f2)
HEALTH_URL = http://$(BIND_ADDR)/public/v1/warpt/healthz

help:
	@echo "Daemon edge (tailnet default — host network for ALLOWED_IPS)"
	@echo ""
	@echo "  make up          Start nginx on TAILSCALE_BIND_ADDR:80"
	@echo "  make down        Stop tailnet stack"
	@echo "  make restart     Restart nginx"
	@echo "  make logs        Follow nginx logs"
	@echo "  make ps          Show container status"
	@echo "  make health      Curl healthz via edge bind address"
	@echo "  make listen      Show listeners on port 80"
	@echo "  make reload      Reload nginx config"
	@echo "  make env-check   Verify TAILSCALE_BIND_ADDR is a local IPv4"
	@echo "  make up-public   Start with Cloudflare tunnel overlay"
	@echo "  make down-public Stop public overlay stack"

up: env-check
	$(COMPOSE_TAILNET) up -d

down:
	$(COMPOSE_TAILNET) down

restart:
	$(COMPOSE_TAILNET) restart nginx

logs:
	$(COMPOSE_TAILNET) logs -f nginx

ps:
	$(COMPOSE_TAILNET) ps

health:
	@curl -sf "$(HEALTH_URL)" && echo "daemon-edge: ok ($(BIND_ADDR))" || echo "daemon-edge: unreachable ($(HEALTH_URL))"

listen:
	@ss -tlnp | grep ':80' || echo "nothing listening on port 80"

reload:
	$(COMPOSE_TAILNET) exec nginx nginx -s reload

env-check:
	@test -f .env || (echo "missing .env — copy .env.example and set TAILSCALE_BIND_ADDR" && exit 1)
	@test -n "$(BIND_ADDR)" || (echo "TAILSCALE_BIND_ADDR not set in .env" && exit 1)
	@ip -4 addr show | grep -qE "[[:space:]]inet $(BIND_ADDR)/" \
		|| (echo "TAILSCALE_BIND_ADDR=$(BIND_ADDR) is not a local IPv4 on this host; run: tailscale ip -4" && exit 1)

up-public:
	$(COMPOSE_PUBLIC) up -d

down-public:
	$(COMPOSE_PUBLIC) down
