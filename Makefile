# PULSE developer targets (Rust workspace).
.PHONY: help build test lint fmt run serve clean

help:           ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-10s\033[0m %s\n", $$1, $$2}'

build:          ## Build the workspace
	cargo build --workspace

test:           ## Run the test suite (hermetic; reuses tests/fixtures/gdelt)
	cargo test --workspace

lint:           ## Clippy with warnings denied
	cargo clippy --workspace --all-targets -- -D warnings

fmt:            ## Check formatting
	cargo fmt --all -- --check

run:            ## Demo the GDELT→DuckDB engine on recorded fixtures (pulsectl)
	cargo run -p pulsectl -- run --fixtures tests/fixtures/gdelt --topic "Sahel stability" --keywords Sahel,coup

serve:          ## Run the axum HTTP/SSE server (http://localhost:5000; PULSE_LIVE=1 for live GDELT)
	cargo run -p pulse-server

clean:          ## Remove build artifacts
	cargo clean
