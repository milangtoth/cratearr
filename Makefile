.DEFAULT_GOAL := help
.PHONY: help setup dev dev-mock build check fmt docker

help: ## List the commands
	@awk -F ':.*## ' '/^[a-z-]+:.*## /{printf "%-10s %s\n", $$1, $$2}' Makefile

setup: ## Install the frontend dependencies
	cd web && pnpm install

dev: ## Backend on :5055 and frontend with hot reload on :5173
	@trap 'kill 0' INT TERM EXIT; \
	CRATEARR_DATA_DIR=./data cargo run --no-default-features & \
	(cd web && pnpm dev) & \
	wait

dev-mock: ## Frontend only, with fixture data
	cd web && pnpm dev:mock

build: ## Release binary with the UI embedded: target/release/cratearr
	cd web && pnpm build
	cargo build --release --locked

check: ## Everything CI checks, except the Docker build
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --no-default-features --locked -- -D warnings
	cargo test --workspace --no-default-features --locked
	cd web && pnpm format:check && pnpm lint && pnpm typecheck && pnpm build

fmt: ## Format everything
	cargo fmt --all
	cd web && pnpm format

docker: ## Build the image as cratearr:dev
	docker build -t cratearr:dev .
