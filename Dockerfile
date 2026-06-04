# PULSE — multi-stage OCI image.
# Serves the analytics engine via `pulse-server` (axum HTTP/SSE); also ships the `pulsectl` CLI.

# ── build stage ──────────────────────────────────────────────────────────────
FROM rust:1-slim AS builder
WORKDIR /build
# DuckDB's `bundled` feature compiles the C++ amalgamation via the `cc` crate → needs a C/C++ toolchain.
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential \
    && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY tests/fixtures ./tests/fixtures
RUN cargo build --release -p pulse-server -p pulsectl

# ── runtime stage ────────────────────────────────────────────────────────────
FROM debian:trixie-slim AS runtime
# ca-certificates for rustls (live GDELT); libstdc++ ships in the base for the C++ DuckDB core.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /build/target/release/pulse-server /usr/local/bin/pulse-server
COPY --from=builder /build/target/release/pulsectl /usr/local/bin/pulsectl
COPY --from=builder /build/tests/fixtures ./tests/fixtures

# Serve on $PORT (default 8080); fixtures by default, set PULSE_LIVE=1 for live GDELT.
ENV PORT=8080 \
    PULSE_FIXTURES=/app/tests/fixtures/gdelt
EXPOSE 8080

# Drop privileges.
RUN useradd --uid 10001 --no-create-home --shell /usr/sbin/nologin pulse
USER pulse
ENTRYPOINT ["pulse-server"]
