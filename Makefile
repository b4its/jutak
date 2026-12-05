-include .env

BIND_HOST     ?= 0.0.0.0
FRONTEND_PORT ?= 3000
BACKEND_PORT  ?= 8080
HOST_UID      ?= $(shell id -u)
HOST_GID      ?= $(shell id -g)
export HOST_UID HOST_GID
LAN_IPS        = $(shell ip -4 -o addr show scope global 2>/dev/null | awk '$$2 !~ /^(lo|docker|br-|veth|virbr)/ {split($$4,a,"/"); print a[1]}')

COMPOSE := $(shell docker compose version >/dev/null 2>&1 && echo "docker compose" || echo "docker-compose")

.DEFAULT_GOAL := help

.PHONY: help ports up up-build up-fg down down-v build build-frontend build-backend \
        rebuild restart stop start ps status logs logs-frontend logs-backend \
        health urls shell-frontend shell-backend test test-backend test-frontend \
        dev dev-frontend dev-backend clean clean-media

help: ## Show available Makefile commands
	@printf "\n\033[1mJUTAK Data Studio — Makefile Commands\033[0m\n\n"
	@awk 'BEGIN {FS = ":.*##"; printf "  \033[36m%-18s\033[0m %s\n", "TARGET", "DESCRIPTION"} /^[a-zA-Z0-9_-]+:.*?##/ { printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2 }' $(MAKEFILE_LIST)
	@printf "\n"

media-dirs:
	@mkdir -p media

ports: ## Pick unused host ports (removing stale jutak containers holding them) and save them to .env
	@./scripts/select-ports.sh --update-env

urls: ## Show local and LAN URLs reachable from other devices on the network
	@printf "\nLocal Frontend : http://localhost:%s\n" "$(FRONTEND_PORT)"
	@printf "Local Backend  : http://localhost:%s/api/health\n" "$(BACKEND_PORT)"
	@for ip in $(LAN_IPS); do \
		printf "LAN Frontend   : http://%s:%s\n" "$$ip" "$(FRONTEND_PORT)"; \
		printf "LAN Backend    : http://%s:%s/api/health\n" "$$ip" "$(BACKEND_PORT)"; \
	done
	@printf "Bind Host      : %s (accessible to devices on the same network)\n\n" "$(BIND_HOST)"

up: ports media-dirs ## Build and start frontend and backend containers on all interfaces (LAN-accessible)
	BIND_HOST="$(BIND_HOST)" $(COMPOSE) up -d --build
	@$(MAKE) --no-print-directory urls

up-build: up ## Alias for up (build images and start all containers in background)

up-fg: ports media-dirs ## Start all containers in foreground (attached)
	BIND_HOST="$(BIND_HOST)" $(COMPOSE) up --build

down: ## Stop and remove containers and network
	$(COMPOSE) down --remove-orphans

down-v: ## Stop containers, remove network, volumes, and orphan containers
	$(COMPOSE) down -v --remove-orphans

build: ## Build Docker images for all services
	$(COMPOSE) build

build-frontend: ## Build only the frontend Docker image
	$(COMPOSE) build frontend

build-backend: ## Build only the backend Docker image
	$(COMPOSE) build backend

rebuild: ## Rebuild all Docker images from scratch without cache
	$(COMPOSE) build --no-cache

restart: ## Restart all running containers
	$(COMPOSE) restart

stop: ## Stop containers without removing them
	$(COMPOSE) stop

start: ## Start previously stopped containers
	$(COMPOSE) start

ps: ## Show container status
	$(COMPOSE) ps

status: ps ## Alias for ps

logs: ## Follow logs for all services
	$(COMPOSE) logs -f --tail=100

logs-frontend: ## Follow frontend container logs
	$(COMPOSE) logs -f --tail=100 frontend

logs-backend: ## Follow backend container logs
	$(COMPOSE) logs -f --tail=100 backend

health: ## Check health endpoints on localhost and detected LAN interfaces
	@printf "Checking backend  (http://127.0.0.1:%s/api/health)... " "$(BACKEND_PORT)"
	@curl -fsS "http://127.0.0.1:$(BACKEND_PORT)/api/health" && printf "\n"
	@printf "Checking frontend (http://127.0.0.1:%s/)... " "$(FRONTEND_PORT)"
	@curl -fsS -o /dev/null -w "HTTP %{http_code}\n" "http://127.0.0.1:$(FRONTEND_PORT)/"
	@printf "Checking proxy    (http://127.0.0.1:%s/api/health)... " "$(FRONTEND_PORT)"
	@curl -fsS "http://127.0.0.1:$(FRONTEND_PORT)/api/health" && printf "\n"
	@for ip in $(LAN_IPS); do \
		printf "Checking LAN FE   (http://%s:%s/)... " "$$ip" "$(FRONTEND_PORT)"; \
		curl -fsS -o /dev/null -w "HTTP %{http_code}\n" "http://$$ip:$(FRONTEND_PORT)/"; \
		printf "Checking LAN API  (http://%s:%s/api/health)... " "$$ip" "$(BACKEND_PORT)"; \
		curl -fsS "http://$$ip:$(BACKEND_PORT)/api/health" && printf "\n"; \
	done

shell-frontend: ## Open shell inside frontend container
	$(COMPOSE) exec frontend sh

shell-backend: ## Open shell inside backend container
	$(COMPOSE) exec backend sh

test-backend: ## Run Rust unit/integration tests and Clippy lints
	cd backend && cargo test && cargo clippy --all-targets -- -D warnings

test-frontend: ## Run Svelte typecheck and static production build
	cd frontend && pnpm run check && pnpm run build

test: test-backend test-frontend ## Run all backend and frontend checks

dev-backend: media-dirs ## Run Rust backend locally without Docker
	cd backend && JUTAK_MEDIA_DIR="$(CURDIR)/media" cargo run --release

dev-frontend: media-dirs ## Run Vite dev server on all interfaces without Docker
	cd frontend && pnpm dev --host "$(BIND_HOST)"

dev: dev-frontend ## Run full local dev stack (Vite auto-starts Rust backend)

clean: ## Remove local build artifacts (target, build, .svelte-kit)
	rm -rf backend/target frontend/build frontend/.svelte-kit

clean-media: ## Remove stored CSV/JSON files inside media/
	rm -rf media/*
