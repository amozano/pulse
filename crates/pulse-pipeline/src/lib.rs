//! The PULSE analysis pipeline as a reusable library — the GDELT ingest → DuckDB analytics slice.
//!
//! Both `pulsectl` (CLI) and `pulse-server` (HTTP/SSE) call [`analyze_with_source`] so the
//! orchestration lives in exactly one place. The result is a typed, serializable [`AnalysisReport`]
//! (the same shape the observatory UI consumes).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use pulse_analytics::{instability_risk, mean_baseline, merge_timelines};
use pulse_core::{CulturomicsQuery, Forecast, GeoCell, TimeSeries};
use pulse_data::{FixtureFetcher, GdeltConfig, GdeltDocClient, HttpFetcher, ReqwestFetcher, Store};

/// Re-exported so downstream crates (e.g. pulse-server) can name the pipeline error without
/// depending on pulse-data directly.
pub use pulse_data::DataError;

/// Compact summary of the retrieved corpus (the full set stays in the store for math).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorpusSummary {
    pub articles: usize,
    pub languages: BTreeMap<String, usize>,
    pub cache_hit_ratio: f64,
    pub sources: Vec<String>,
}

/// Everything one query produces: corpus stats, the merged GDELT time series (with anomalies),
/// the DuckDB columnar aggregation, geo cells (both paths), the tone baseline, and the forecast.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisReport {
    pub query: CulturomicsQuery,
    pub corpus: CorpusSummary,
    pub tone_baseline_mean: Option<f64>,
    pub anomaly_count: usize,
    /// Merged GDELT tone+volume timelines with z-score/CUSUM anomalies.
    pub timeseries: Option<TimeSeries>,
    /// Article-derived columnar aggregation from DuckDB (`time_bucket`).
    pub duckdb_timeseries: TimeSeries,
    /// Per-country volume from GDELT's TimelineSourceCountry.
    pub geo: Vec<GeoCell>,
    /// Per-country aggregation from DuckDB (`GROUP BY source_country`).
    pub duckdb_geo: Vec<GeoCell>,
    pub forecast: Option<Forecast>,
}

/// Where ingestion reads from.
#[derive(Debug, Clone)]
pub enum Source {
    /// Recorded fixtures directory (hermetic, offline).
    Fixtures(PathBuf),
    /// Live, free, keyless GDELT DOC 2.0.
    Live,
}

/// Run the slice for `source`, constructing the right transport + a fresh in-memory DuckDB store.
pub async fn analyze_with_source(
    source: &Source,
    q: &CulturomicsQuery,
) -> Result<AnalysisReport, DataError> {
    match source {
        Source::Fixtures(dir) => {
            let mut client = GdeltDocClient::new(
                FixtureFetcher::new(dir.clone()),
                Store::memory()?,
                GdeltConfig::default(),
            );
            analyze(&mut client, q).await
        }
        Source::Live => {
            let mut client = GdeltDocClient::new(
                ReqwestFetcher::new()?,
                Store::memory()?,
                GdeltConfig::default(),
            );
            analyze(&mut client, q).await
        }
    }
}

/// The GDELT ingest → DuckDB analytics slice, generic over the transport.
pub async fn analyze<F: HttpFetcher>(
    client: &mut GdeltDocClient<F>,
    q: &CulturomicsQuery,
) -> Result<AnalysisReport, DataError> {
    // 1. Ingest: corpus + tone/volume/geo timelines.
    let corpus = client.article_list_as_corpus(q).await?;
    let tone = client.tone_timeline(q, 5).await?;
    let volume = client.volume_timeline(q).await?;
    let geo = client.country_timeline(q).await?;

    // 2. DuckDB analytics core: load the corpus, aggregate columnar via SQL.
    let run_id = "pulse";
    client.store().upsert_articles(run_id, &corpus.articles)?;
    let duckdb_timeseries = client.store().aggregate_timeseries(run_id, "1d")?;
    let duckdb_geo = client.store().aggregate_geo(run_id)?;

    // 3. Deterministic analytics: merge tone+volume + anomalies, baseline tone, risk forecast.
    let merged = merge_timelines(Some(&tone), Some(&volume));
    let forecast = merged.as_ref().map(|m| instability_risk(m, "14d"));
    let anomaly_count = merged.as_ref().map(|m| m.anomalies.len()).unwrap_or(0);
    let tone_baseline_mean = mean_baseline(&corpus.articles);

    let mut languages = BTreeMap::new();
    for a in &corpus.articles {
        *languages.entry(a.language.clone()).or_insert(0usize) += 1;
    }

    Ok(AnalysisReport {
        query: q.clone(),
        corpus: CorpusSummary {
            articles: corpus.articles.len(),
            languages,
            cache_hit_ratio: corpus.cache_hit_ratio,
            sources: corpus.sources,
        },
        tone_baseline_mean,
        anomaly_count,
        timeseries: merged,
        duckdb_timeseries,
        geo,
        duckdb_geo,
        forecast,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> Source {
        Source::Fixtures(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gdelt"),
        )
    }

    #[tokio::test]
    async fn analyze_fixtures_end_to_end() {
        let q = CulturomicsQuery::new("Sahel stability").with_keywords(["Sahel", "coup"]);
        let r = analyze_with_source(&fixtures(), &q).await.unwrap();
        assert_eq!(r.corpus.articles, 5);
        assert_eq!(r.corpus.languages.get("fra"), Some(&2));
        assert_eq!(r.geo[0].country_code, "Mali");
        assert_eq!(
            r.duckdb_timeseries.metric_keys,
            vec!["volume", "tone_baseline"]
        );
        let fc = r.forecast.expect("forecast");
        assert_eq!(fc.direction, "escalating");
    }
}
