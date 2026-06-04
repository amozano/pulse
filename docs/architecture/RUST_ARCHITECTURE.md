# PULSE — Architecture

PULSE is a **Cognitive Culturomics Engine**: it measures the tone, emotion, and competing narratives
of global news (GDELT) across **time and space**, and turns that into a transparent
**instability-risk forecast** plus an interactive observatory. It is an all-Rust Cargo workspace
engineered for throughput, reproducibility, and operability at scale.

This document is the authoritative design. The feature roadmap is in [`ROADMAP.md`](ROADMAP.md).

---

## 1. Design principles

1. **Determinism at the edges, intelligence in the middle, honesty in the figures.** Fetching,
   caching, and *all math* are reproducible, tested code with **no LLM**. LLM agents only interpret
   and narrate, and only via **schema-validated** structured output. Every chart traces to data;
   every forecast wears its uncertainty.
2. **One canonical model.** Every layer speaks the [`pulse-core`](../../crates/pulse-core) types. No
   raw maps cross a boundary — the UI renders models, agents emit models, the store persists models.
3. **Typed, explicit control flow.** Orchestration is plain `tokio`: independent work runs
   concurrently, dependent work runs in sequence. No hidden global state.
4. **Baseline + cognitive, always both.** The dictionary tone (GDELT AvgTone/GCAM) is the cheap,
   reproducible baseline; the LLM read is the deep one. We compute and show both — divergence is a
   feature.
5. **Cost-aware.** GDELT (free, keyless) does the heavy lifting; LLMs run on down-sampled, deduped,
   pre-aggregated inputs encoded compactly (TOON). Cache aggressively (DuckDB). Track tokens/cost.
6. **Operable by default.** Structured logs/traces/metrics, health checks, graceful shutdown, and
   horizontal scale-out are first-class, not afterthoughts.

---

## 2. The workspace (crate map)

```
crates/
├── pulse-core        # canonical domain models (serde) — the lingua franca           [✅ built]
├── pulse-data        # GDELT DOC 2.0 client (reqwest) + DuckDB cache/store + normalize [✅ built]
├── pulse-analytics   # tone baseline · time series · anomalies · forecast (no LLM)     [✅ built]
├── pulse-pipeline    # analyze(): the engine as a reusable lib (shared by CLI + server)[✅ built]
├── pulse-server      # axum HTTP/SSE (/healthz, /api/run[/stream])                     [✅ built]
├── pulsectl          # CLI: runs ingest → DuckDB analytics end-to-end                  [✅ built]
├── pulse-vector      # Qdrant client: embeddings + narrative/semantic search           [⬜ planned]
└── pulse-agents      # rig agent mesh + toon-rust context (retrieval/tone/.../synth)   [⬜ planned]
```

| Crate | Responsibility | Key deps |
|---|---|---|
| **pulse-core** | `CulturomicsQuery`, `Corpus`/`Article`, `TimeSeries`/`TonePoint`/`Anomaly`, `GeoCell`, `Forecast`, `EmotionVector`; `make_article_id`. Pure types. | `serde`, `chrono`, `sha1` |
| **pulse-data** | GDELT DOC 2.0 client over an injectable `HttpFetcher` (cache→network→guard→cache, retry/backoff, non-JSON guard); DuckDB store (response cache + columnar `articles` with `time_bucket`/`GROUP BY`); normalizers. | `reqwest` (rustls), `duckdb` (bundled), `tokio` |
| **pulse-analytics** | Deterministic, LLM-free: `normalize/mean_baseline`, `rolling_mean`, `zscore_anomalies`, `cusum_changepoints`, `merge_timelines`, `instability_risk`. | `pulse-core` |
| **pulse-pipeline** | The `analyze()` engine + typed `AnalysisReport`; one orchestration shared by the CLI and the server. | the libs above |
| **pulse-server** | **axum** app: `GET /healthz`, `POST /api/run`, `GET /api/run/stream` (SSE), `TraceLayer` + request timeout, graceful shutdown. | `axum`, `tokio`, `tower-http`, `tracing` |
| **pulsectl** | Operator CLI / smoke harness for the engine. | `clap`, the libs |
| **pulse-vector** *(planned)* | Embed sampled articles; upsert to **Qdrant**; semantic + narrative-cluster search; powers the narrative-ecosystem graph. | `qdrant-client`, an embedding provider |
| **pulse-agents** *(planned)* | The cognitive mesh on **rig**: retrieval, cognitive tone, narrative, geo-temporal, forecasting, synthesis. Structured output via `schemars` JSON Schema; context encoded with **toon-rust**. | `rig-core`, `toon`, `schemars` |

---

## 3. System diagram

```mermaid
flowchart TB
    subgraph Client
      WEB["web/ · Observatory (ECharts)\nSSE consumer"]
    end
    subgraph Server["pulse-server (axum / tokio)"]
      API["REST + SSE\nsessions · DashboardPayload"]
    end
    subgraph Brain["pulse-agents (rig + toon-rust)"]
      SUP["supervisor"] --> RET["retrieval"]
      RET --> ANA["tone · narrative · geo-temporal (parallel)"]
      ANA --> FC["forecasting"]
      FC --> SYN["synthesis → CulturomicsBrief"]
    end
    subgraph Deterministic["deterministic core (no LLM)"]
      PIPE["pulse-pipeline · analyze()"]
      DATA["pulse-data\nGDELT client · DuckDB"]
      ANL["pulse-analytics\ntone · timeseries · forecast"]
      VEC["pulse-vector\nQdrant embeddings/search"]
    end
    GDELT[("api.gdeltproject.org\nkeyless")]:::ext
    LLM[("LLM provider\nvia rig (pluggable)")]:::ext

    WEB <-->|HTTP + SSE| API
    API --> PIPE
    API --> SUP
    PIPE --> DATA
    PIPE --> ANL
    RET -->|tools| DATA
    ANA -->|tools| VEC
    DATA -->|canonical models| ANL
    GDELT -.->|raw| DATA
    LLM -.->|completions / embeddings| Brain
    classDef ext fill:#334155,stroke:#0F172A,color:#E2E8F0,stroke-dasharray:4 4;
```

---

## 4. Data flow (one query, end to end)

1. **UI** posts a `CulturomicsQuery` (topic + optional region/window/languages/domain) to **pulse-server**.
2. **Server** runs the pipeline, streaming progress + figure events over **SSE** and collecting typed
   artifacts (and, with the agent layer, opening a persistent session and running the supervisor).
3. **pulse-data** calls GDELT DOC 2.0 → `store` caches raw → `normalize()` → `Corpus` (deduped; a
   capped, publisher-spread sample for LLM passes; the full set for math).
4. **pulse-analytics** (deterministic, over DuckDB) computes the GCAM tone baseline, the merged
   tone+volume time series with anomalies/change-points, geo aggregates, and the forecast.
5. **Analyst agents** add the cognitive layer: LLM tone/emotion on the *sample*, narrative clustering
   over **Qdrant** embeddings, anomaly/forecast *narration*. Inputs are encoded with **TOON** to cut
   tokens; outputs are **schema-validated**.
6. **synthesis** merges everything → `CulturomicsBrief` + a `DashboardPayload` (the figures).
7. **Server** persists artifacts, pushes the dashboard payload, and finishes the SSE stream.

---

## 5. Technology decisions (with rationale & honest trade-offs)

| Area | Decision | Why | Notes / alternatives |
|---|---|---|---|
| Language | **Rust** | Throughput + memory safety for a high-concurrency ingest/analytics service; one toolchain for data, math, vectors, agents, and serving; trivial, dependency-free deployment artifacts. | — |
| Analytics / cache | **DuckDB** (`duckdb`, bundled) | Columnar, embedded, SQL `time_bucket`/aggregation over cached GDELT; zero-ops; Arrow-native. | `bundled` compiles the C++ amalgamation (slow first build, needs a C/C++ toolchain). Pure-Rust `polars` is a fallback for the math; DuckDB is kept for the SQL surface. |
| HTTP client | **reqwest** + **rustls** | Async, HTTP/2, test-friendly; rustls avoids a system OpenSSL dependency (clean containers). | Behind the `HttpFetcher` trait → swappable + hermetically testable. |
| Models / schema | **serde** (+ **schemars** for agent I/O) | Validation at every boundary; JSON Schema drives LLM structured output and the UI contract. | — |
| Agent framework | **rig** (`rig-core`) | Idiomatic Rust LLM agents/pipelines; **provider-pluggable** (Anthropic / OpenAI / Gemini / local). | Workflow = explicit `tokio` fan-out/sequence; provider chosen by config. |
| Context encoding | **toon-rust** (TOON) | Token-Oriented Object Notation packs the structured corpus/figures into far fewer tokens than JSON for LLM prompts → cheaper, larger effective context. | Used only for *prompt* encoding; the wire/UI contract stays JSON. |
| Vector search | **Qdrant** | Best-in-class Rust vector DB for narrative clustering, semantic retrieval, and dedup at scale; runs embedded or as a service; payload filtering fits per-language/per-country slicing. | Embeddings via the configured provider; HNSW params tuned per corpus size. |
| Serving | **axum / tokio** (primary) | Native async, first-class SSE (`axum::response::sse`) + WebSocket, `tower` middleware (timeouts, tracing, CORS, rate-limit); runs the **stateful** analytical core with native DuckDB/Qdrant clients. | **Spin/WASI** is a good fit for *stateless edge* functions, but the heavy core (native DuckDB C++, Qdrant client, rig with native TLS) does not target `wasm32-wasi` cleanly today. **Plan:** axum for the engine; optionally a thin **Spin** edge tier in front. |
| Sessions | **Postgres** (prod) / SQLite (dev) via `sqlx` | Durable sessions + run history; async. | DuckDB stays for analytics; Postgres for transactional session state. |
| Observability | **tracing** + **OpenTelemetry** (OTLP) | Structured spans across ingest→analytics→agents→synthesis; metrics (latency, cache-hit, tokens/cost) and traces export to any OTel backend. | `tracing-subscriber` JSON logs; `metrics` for counters/histograms. |
| Config | **figment** (env + file) + typed `Settings` | One typed source of truth; 12-factor env overrides. | Secrets from env / secret manager, never in code. |
| Deployment | **OCI containers** (`Dockerfile`), cloud-agnostic | Single static-ish binary + slim runtime; horizontal scale-out behind a load balancer; Qdrant + Postgres as managed/stateful services. | Runs on Cloud Run / ECS / GKE / k8s. Scheduled 15-min GDELT refresh via a cron sidecar/job. |
| Tests | **cargo test** + recorded fixtures; opt-in `--live` | Hermetic, deterministic, network-free CI via an injectable `HttpFetcher`. | Live tests gated behind a flag/env. |

---

## 6. The cognitive mesh (pulse-agents, on rig)

A `tokio` orchestration:

- **supervisor** — parse intent → `CulturomicsQuery`; own the final voice.
- **retrieval** — call `pulse-data` tools (GDELT + Search grounding) → assemble `Corpus`.
- **tone / narrative / geo-temporal** — run **concurrently**; cognitive emotion read, competing-narrative
  clustering (over `pulse-vector`/Qdrant), anomaly interpretation.
- **forecasting** — narrate the deterministic `instability_risk` with scenarios + caveats.
- **synthesis** — merge into a `CulturomicsBrief` + `DashboardPayload`.

**Structured output:** each analyst agent emits a `schemars`-derived JSON Schema and the model is
constrained to it. Tool-using agents are split from structuring agents to respect the
"tools XOR constrained-output" limitation. **Context** is encoded with **toon-rust** to minimize
tokens on the sampled corpus and the figures.

---

## 7. Serving & scale (pulse-server)

- **axum** app: `POST /api/run` returns an `AnalysisReport`; `GET /api/run/stream` streams progress +
  figure events over **SSE**; `GET /healthz`; (planned) static mount for `web/` and session history.
- **Stateless workers, stateful backends.** The server process is horizontally scalable; state lives
  in **Postgres** (sessions) + **Qdrant** (vectors) + **DuckDB** (per-run analytics/cache, node-local
  or on object storage).
- **Backpressure & limits** via `tower` (concurrency limits, timeouts, rate-limit, request tracing).
- **Edge (optional):** a thin **Spin/WASI** function tier can front the engine for cheap, globally
  distributed read endpoints (cached briefs, health, static) without pulling the native core into WASM.

---

## 8. Non-goals & honest caveats
- PULSE **consumes** GDELT; it does not re-derive GDELT's petabyte backend.
- Forecasts are **risk signals with explicit uncertainty** — media tone is a *proxy*, not ground truth.
- DuckDB-in-WASM and a fully-Spin deployment are explicitly *not* on the critical path; axum is the
  primary runtime precisely because the analytical core is native.
