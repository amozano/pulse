# PULSE — Roadmap

Feature milestones. Companion to [`RUST_ARCHITECTURE.md`](RUST_ARCHITECTURE.md). Each milestone ships
a working, tested increment; nothing is merged red.

| # | Milestone | Crates / work | Acceptance |
|---|---|---|---|
| **M1 · Data + analytics core** ✅ | GDELT ingest + DuckDB analytics. | `pulse-core`, `pulse-data`, `pulse-analytics`, `pulse-pipeline`, `pulsectl`. | Hermetic tests green; `pulsectl run` produces tone/timeseries/anomaly/geo/forecast JSON (fixtures + `--live`). |
| **M2 · Serving** ✅ | HTTP/SSE API over the engine. | `pulse-server` (axum): `GET /healthz`, `POST /api/run`, `GET /api/run/stream` (SSE), `TraceLayer` + timeout + graceful shutdown. | `/api/run` returns the `AnalysisReport`; SSE streams `status`→`report`→`done`; oneshot tests green + verified live. |
| **M3 · Vector layer** ⬜ | Embeddings + semantic/narrative search. | `pulse-vector` (Qdrant): embed sampled articles, upsert, k-NN + cluster; narrative-graph helper. | Narrative clustering is deterministic + tested against fixtures; Qdrant up/down handled gracefully. |
| **M4 · Cognitive agent mesh** ⬜ | The LLM layer. | `pulse-agents` on **rig**: supervisor + retrieval + tone + narrative + geo-temporal + forecasting + synthesis; `schemars` structured output; **toon-rust** context; provider-pluggable LLM. | Golden-case eval: grounded `CulturomicsBrief` (sections + citations); structured output validates; agent trace streams over SSE. |
| **M5 · Sessions + dashboard** ⬜ | Durable runs + the served UI. | Persistent sessions (Postgres/SQLite via `sqlx`); `DashboardPayload`; serve `web/` (ECharts) from `pulse-server`. | A query persists; the observatory renders tone timeline · emotion radar · geo · narrative graph · forecast gauge. |
| **M6 · Hardening & scale** ⬜ | Production ops. | OpenTelemetry traces/metrics, token/cost dashboards, autoscaling, rate limits, a scheduled 15-min GDELT refresh job, SLOs + alerts; optional Spin edge tier. | SLOs defined and met; load/chaos tested; cost per query tracked. |

## Current status

- ✅ **M1** + **M2** complete: the deterministic GDELT → DuckDB analytics engine runs end-to-end and
  is served over HTTP/SSE by `pulse-server`. Hermetic tests pass (clippy-clean, rustfmt-clean); the
  server is verified live (`/healthz`, `/api/run`, `/api/run/stream`).
- ➡️ **Next:** **M3** (Qdrant vector layer) and **M4** (rig agent mesh + toon-rust) add the cognitive
  layer the server streams; then **M5** (sessions + dashboard) and **M6** (hardening).

## Conventions

- **Fixtures are the source of truth.** Tests read `tests/fixtures/gdelt/*` via an injectable
  `HttpFetcher`; re-record when GDELT shapes change and update the asserted values.
- **Inject external dependencies behind traits** (like `HttpFetcher`) so every milestone stays
  hermetically testable; gate live integration tests behind a flag/env.
- **Each milestone keeps the build green** — `cargo fmt --check`, `clippy -D warnings`, `cargo test`.
