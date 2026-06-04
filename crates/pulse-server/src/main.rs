//! `pulse-server` binary — bind, serve, and shut down gracefully.
//!
//! Config (env): `PORT` (default 5000), `PULSE_LIVE=1` to hit live GDELT, else `PULSE_FIXTURES`
//! dir (default `tests/fixtures/gdelt`). `RUST_LOG` controls tracing (default `info`).

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use pulse_pipeline::Source;
use pulse_server::{app, AppState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let source = source_from_env();
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(5000);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("pulse-server listening on http://{addr} (source: {source:?})");

    axum::serve(listener, app(AppState::new(source)))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

fn source_from_env() -> Source {
    let live = std::env::var("PULSE_LIVE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if live {
        Source::Live
    } else {
        let dir = std::env::var("PULSE_FIXTURES").unwrap_or_else(|_| "tests/fixtures/gdelt".into());
        Source::Fixtures(PathBuf::from(dir))
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
