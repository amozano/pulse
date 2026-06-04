# 🌍 PULSE: Predictive Understanding of Large-Scale Events
### A Cognitive Culturomics Engine

![Engine](https://img.shields.io/badge/Engine-Rust-7c3aed?style=for-the-badge&logo=rust)
![Data](https://img.shields.io/badge/Data-GDELT%202.0%20(DOC%20API)%20%C2%B7%20DuckDB-06b6d4?style=for-the-badge&logo=duckdb)
![Vectors](https://img.shields.io/badge/Vectors-Qdrant%20%C2%B7%20rig%20agents-10b981?style=for-the-badge)
![Status](https://img.shields.io/badge/status-active%20development-f59e0b?style=for-the-badge)

> **PULSE** is an LLM-native, real-time-ish, geo-temporal observatory of the *global societal mood*.
> It measures the **tone, emotion, and competing narratives** of world news **across time and space**
> to map — and forecast — large-scale human behavior.

> ### 🦀 Built in Rust
> PULSE is a Cargo workspace ([`crates/`](crates/)) engineered for throughput, reproducibility, and
> operability at scale: **DuckDB** analytics, **Qdrant** vector search, **rig** agents with
> **toon-rust** context, and an **axum** HTTP/SSE serving layer. The data → analytics → serving core
> is implemented and tested today (`GET /healthz`, `POST /api/run`, `GET /api/run/stream`); the
> cognitive layer is on the [roadmap](docs/architecture/ROADMAP.md). Target design lives in
> **[`docs/architecture/`](docs/architecture/)**.

---

## 📜 The lineage: from word-counting to a cognitive observatory

PULSE stands at the end of a 15-year arc of measuring culture from text (and now images) at scale.

| Era | Breakthrough | What it measured |
|---|---|---|
| **2010–11 · Culturomics 1.0** | Michel & Aiden — Google Books n-grams | word **frequency** over time |
| **2011 · Culturomics 2.0** | **Kalev Leetaru**, *First Monday* | + **tone / sentiment** over **time *and* space** → *forecasting* |
| **2013 · GDELT 1.0** | Leetaru & Schrodt — open data initiative | operationalized it: daily CAMEO events + thousands of emotional/thematic dimensions |
| **2015 · GDELT 2.0** | hyper-real-time | **15-minute** updates, **65+ languages live-translated** (100+ monitored), the Global Knowledge Graph + **GCAM** (2,300+ emotional measures) |
| **2015+ · Multi-modal (VGKG)** | computer vision on news | the **visual** societal signal — imagery + TV news captions |
| **2020+ · Cognitive Culturomics** | LLMs replace dictionaries | **nuance, sarcasm, framing**, competing narrative ecosystems |
| **2018+ · Conservation Culturomics** | cross-disciplinary | the same method, applied to human–nature signals |
| **→ now · PULSE** | this project | **LLM-judged** tone + emotion + narrative over real GDELT, **mapped in time & space**, with **forecasts** |

### Culturomics 2.0, in one paragraph
In 2011 Kalev Leetaru analyzed ~**100 million news articles** spanning decades and showed that the
**emotional tone** of global coverage, tracked **in time and space**, could *forecast* large-scale
human behavior. The study built a **2.4-petabyte network** mapping **~10 billion relationships**
between people, places, and things — and famously demonstrated that a sustained collapse in media
tone *preceded* the Arab Spring in Tunisia and Egypt, and that geographic tone clustering could
narrow the search for Osama bin Laden. (Leetaru, 2011 — [First Monday](https://firstmonday.org/ojs/index.php/fm/article/view/3663/3040);
GDELT's high-resolution figures — [GDELT blog](https://blog.gdeltproject.org/culturomics-2-0-high-resolution-figures/).)

**PULSE modernizes every part of that idea:** the dictionary tone score becomes a **multi-dimensional
cognitive read** from an LLM (emotion vectors, stance, framing, sarcasm); the static study becomes a
**live agentic pipeline** over real GDELT; and the "high-resolution figures" become an **interactive
observatory**.

---

## 🧠 What PULSE does

Ask about a topic/region (e.g. *"Sahel stability,"* *"semiconductor trade,"* *"public mood on
wolves in Europe"*). PULSE:

1. **Pulls** real global coverage from **GDELT DOC 2.0** (+ Google Search grounding) across languages.
2. **Measures tone two ways, side by side** — the GDELT **dictionary baseline** *and* an LLM
   **cognitive read** (emotion vector + stance + frame + sarcasm) — and surfaces where they **diverge**
   (the thing a lexicon cannot see).
3. **Tracks it over time** — a smoothed trajectory with **anomaly & change-point detection**.
4. **Maps it over space** — per-country tone & volume.
5. **Forecasts** — a transparent **instability-risk** signal (the Arab-Spring move), *with explicit
   uncertainty, drivers, and caveats* — never a bare prediction.
6. **Synthesizes** a **Culturomics Brief** (*Key Insights · Historical Context · Major Risks ·
   Mitigations*) plus the tone summary, forecast, and citations.

Everything streams live over Server-Sent Events as the engine works.

### The four modern evolution pillars → PULSE capabilities
- **A · Real-time GDELT** → the GDELT DOC 2.0 data layer + 15-min-grain time series. *(built)*
- **B · Multi-modal (VGKG)** → a Visual Intelligence agent over news imagery / TV. *(roadmap)*
- **C · LLM cognitive culturomics** → the tone + narrative agents. *(roadmap)*
- **D · Conservation culturomics** → a domain-pack abstraction to retarget the engine. *(roadmap)*

---

## 🏗️ Architecture

**Guiding principle — *determinism at the edges, intelligence in the middle, honesty in the figures.***
Fetching, caching, and all math are reproducible, tested Rust (`pulse-data` / `pulse-analytics`). LLM
agents only interpret and narrate, always via **schema-validated** structured output. Every chart
traces back to data; every forecast wears its uncertainty.

```mermaid
flowchart BT
    classDef default rx:8px,ry:8px;
    classDef webLayer fill:#6366F1,stroke:#4F46E5,stroke-width:2px,color:#FFFFFF;
    classDef srvLayer fill:#10B981,stroke:#059669,stroke-width:2px,color:#FFFFFF;
    classDef agtLayer fill:#F59E0B,stroke:#D97706,stroke-width:2px,color:#FFFFFF;
    classDef anaLayer fill:#EC4899,stroke:#DB2777,stroke-width:2px,color:#FFFFFF;
    classDef datLayer fill:#3B82F6,stroke:#2563EB,stroke-width:2px,color:#FFFFFF;
    classDef ext fill:#334155,stroke:#0F172A,stroke-width:1px,color:#E2E8F0,stroke-dasharray: 4 4;

    WEB["WEB · Observatory Dashboard (web/)\nTone Timeline · Emotion Radar · Geo · Narrative Graph · Forecast"]:::webLayer
    SERVER["pulse-server (axum/Tokio)\nasync · SSE · sessions"]:::srvLayer
    AGENTS["pulse-agents (rig + toon-rust)\nretrieve → analyze → forecast → synthesize"]:::agtLayer
    VECTOR["pulse-vector (Qdrant)\nnarrative / embedding search"]:::anaLayer
    ANALYTICS["pulse-analytics\ndeterministic · tested · NO LLM"]:::anaLayer
    DATA["pulse-data\nGDELT DOC 2.0 client · DuckDB cache + analytics"]:::datLayer
    EXT_GDELT("EXT · api.gdeltproject.org (keyless)"):::ext
    EXT_LLM("LLM · provider-pluggable via rig"):::ext

    SERVER -- "SSE (trace + events)" --> WEB
    AGENTS -- "drives" --> SERVER
    ANALYTICS --> AGENTS
    DATA --> AGENTS
    VECTOR --> AGENTS
    DATA --> ANALYTICS
    EXT_GDELT -.->|Raw Data| DATA
    EXT_LLM -.->|LLM Calls| AGENTS
```

Full design — crate map, the `rig` agent mesh, `toon-rust` token-efficient context, the Qdrant vector
layer, the axum/SSE serving choice (and why not Spin/WASI for the stateful core), observability, and
deployment — is in **[`docs/architecture/RUST_ARCHITECTURE.md`](docs/architecture/RUST_ARCHITECTURE.md)**.
The feature roadmap is in **[`docs/architecture/ROADMAP.md`](docs/architecture/ROADMAP.md)**.

---

## 🚀 Quickstart

```bash
cargo build --workspace
cargo test  --workspace          # hermetic — reuses tests/fixtures/gdelt/*

# Demo the GDELT → DuckDB analytics engine end-to-end on recorded fixtures (no network):
cargo run -p pulsectl -- run --fixtures tests/fixtures/gdelt --topic "Sahel stability" --keywords Sahel,coup
# …or against live GDELT (free, keyless):
cargo run -p pulsectl -- run --live --topic "Sahel stability" --keywords Sahel,coup
```

Run it as a **service** (axum HTTP/SSE — fixtures by default, `PULSE_LIVE=1` for live GDELT):
```bash
cargo run -p pulse-server               # listening on http://localhost:5000
curl -s localhost:5000/healthz
curl -s localhost:5000/api/run -H 'content-type: application/json' \
     -d '{"topic":"Sahel stability","keywords":["Sahel","coup"]}'
curl -N 'localhost:5000/api/run/stream?topic=Sahel%20stability&keywords=Sahel,coup'
```

Handy: `make build` · `make test` · `make lint` · `make fmt` · `make run` · `make serve`.

> The hermetic test suite needs no credentials or network. GDELT's DOC 2.0 API is **free and keyless**.
> The LLM layer (agents) is provider-pluggable via `rig` — see the architecture doc.

---

## 📡 What a run emits (SSE event types)

| event | payload |
|---|---|
| `status` | progress markers as the engine works |
| `tone` | `ToneAnalysis` — aggregate emotion, cognitive read, **baseline vs. cognitive divergence** |
| `timeseries` | `TimeSeries` — merged tone+volume trajectory with **anomalies / change-points** |
| `geo` | per-source-country tone & volume cells |
| `forecast` | `Forecast` — instability risk, direction, confidence, drivers, **caveats**, scenarios |
| `report` / `brief` | the assembled `AnalysisReport` / `CulturomicsBrief` — sections + tone summary + forecast + citations |

---

## 📦 Repository layout

```text
📦 pulse
├── 📁 crates/                # 🦀 the engine (Cargo workspace)
│   ├── 📁 pulse-core/        #   canonical domain models (serde) — the lingua franca
│   ├── 📁 pulse-data/        #   GDELT DOC 2.0 client + DuckDB cache/store + normalizers
│   ├── 📁 pulse-analytics/   #   tone baseline · time series · anomalies · forecast (no LLM)
│   ├── 📁 pulse-pipeline/    #   the analyze() engine as a reusable library (shared by CLI + server)
│   ├── 📁 pulse-server/      #   axum HTTP/SSE service (/healthz, /api/run[/stream])
│   └── 📁 pulsectl/          #   CLI: runs the ingest → DuckDB → analytics engine end-to-end
├── 📁 web/                   # observatory dashboard (ECharts) — the served UI
├── 📁 tests/fixtures/gdelt/  # recorded GDELT samples (hermetic tests + the CLI/server fixtures mode)
└── 📁 docs/architecture/     # target design + feature roadmap
```

---

## 🛠️ Development workflow

**House rule: every major change updates this README, then gets committed.** The full working
agreement — commit conventions, pre-commit gates, repo orientation — lives in [`CLAUDE.md`](CLAUDE.md).

Pre-commit gates (must be green):
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## 🎯 Non-goals & honest caveats
- PULSE **consumes** GDELT; it does not re-derive GDELT's petabyte backend.
- Forecasts are **risk signals with explicit uncertainty** — media tone is a *proxy* for sentiment,
  not ground-truth instability.
- Scope is **topic/region-scoped queries with caching**, not a planetary firehose on day one.

## 📚 References
- Leetaru, K. (2011). *Culturomics 2.0: Forecasting large-scale human behavior using global news media
  tone in time and space.* First Monday. https://firstmonday.org/ojs/index.php/fm/article/view/3663/3040
- The GDELT Project — https://www.gdeltproject.org · high-resolution figures:
  https://blog.gdeltproject.org/culturomics-2-0-high-resolution-figures/
