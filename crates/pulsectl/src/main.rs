//! `pulsectl` — drive the PULSE Rust engine from the command line.
//!
//! The `run` subcommand runs the engine end-to-end: **GDELT ingest → DuckDB analytics** (via
//! [`pulse_pipeline`]). It prints the [`pulse_pipeline::AnalysisReport`] as JSON — the same shape
//! `pulse-server` serves and the observatory UI consumes. Hermetic by default (recorded fixtures);
//! pass `--live` to hit the free, keyless GDELT DOC 2.0 API.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use pulse_core::{CulturomicsQuery, TimeWindow};
use pulse_pipeline::{analyze_with_source, Source};

#[derive(Parser)]
#[command(
    name = "pulsectl",
    about = "PULSE Rust engine — GDELT ingest → DuckDB analytics"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Ingest GDELT coverage for a topic and compute the deterministic analytics.
    Run(RunArgs),
}

#[derive(Args)]
struct RunArgs {
    #[arg(long)]
    topic: String,
    #[arg(long, value_delimiter = ',')]
    keywords: Vec<String>,
    #[arg(long, value_delimiter = ',')]
    languages: Vec<String>,
    #[arg(long, default_value_t = 75)]
    max_records: u32,
    #[arg(long)]
    timespan: Option<String>,
    /// Read recorded fixtures from this dir (hermetic). Default: tests/fixtures/gdelt.
    #[arg(long)]
    fixtures: Option<PathBuf>,
    /// Hit live GDELT (free, keyless) instead of fixtures.
    #[arg(long)]
    live: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Run(args) => run(args).await,
    }
}

async fn run(args: RunArgs) -> Result<()> {
    let mut q = CulturomicsQuery::new(&args.topic);
    if !args.keywords.is_empty() {
        q.keywords = args.keywords;
    }
    if !args.languages.is_empty() {
        q.languages = args.languages;
    }
    q.max_records = args.max_records;
    if let Some(span) = args.timespan {
        q.window = TimeWindow::span(span);
    }

    let source = if args.live {
        Source::Live
    } else {
        Source::Fixtures(
            args.fixtures
                .unwrap_or_else(|| PathBuf::from("tests/fixtures/gdelt")),
        )
    };

    let report = analyze_with_source(&source, &q).await?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
