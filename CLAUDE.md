# CLAUDE.md — working agreement for the PULSE repo

Instructions for any AI/engineer working in this repo. Read this first.

## ⭐ Standing workflow rule (user directive)

**With every major change: (1) update `README.md` to reflect it, then (2) commit the code.**

- A *major change* = a new crate/module, a new capability or endpoint, a removed/renamed component,
  a dependency or toolchain change, or anything that alters how the project is built, run, or
  structured. (Typo/format-only tweaks are not "major.")
- Keep README sections in sync: badges, architecture, **Repository layout**, and Quickstart.
- Commit in **logical units** with a clear message; don't batch unrelated changes.

## Commit conventions

- Work on a feature branch (current: `feature`). Push only when explicitly asked.
- **Verify before every commit:** `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets -- -D warnings`, and `cargo test --workspace`. Don't commit red.
- End commit messages with the trailer: `Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>`.

## Repo orientation

PULSE is a Cognitive Culturomics engine: it measures the tone/emotion/narrative of global news
(GDELT) across time and space, and turns that into a transparent instability-risk forecast.

- **Workspace** (`crates/`): `pulse-core` (domain models), `pulse-data` (GDELT client + DuckDB
  store), `pulse-analytics` (tone/timeseries/forecast, no LLM), `pulse-pipeline` (the reusable
  `analyze()` engine), `pulse-server` (axum HTTP/SSE), `pulsectl` (CLI). Planned: `pulse-vector`
  (Qdrant), `pulse-agents` (rig + toon-rust).
- **Authoritative design:** `docs/architecture/RUST_ARCHITECTURE.md` + `ROADMAP.md`.
- **Principle:** *determinism at the edges, intelligence in the middle, honesty in the figures* —
  fetching/caching/math are deterministic and tested; LLM agents only interpret, via schema-validated
  structured output.

## Testing

- Tests are **hermetic**: the data/server tests read recorded fixtures from `tests/fixtures/gdelt/`
  via an injectable `HttpFetcher` (a fixture-backed impl for tests, `reqwest` for production), so CI
  needs no network. Re-record fixtures when GDELT shapes change and update the asserted values.

## Handy targets

`make build` · `make test` · `make lint` · `make fmt` · `make run` (CLI demo) · `make serve` (HTTP server).
