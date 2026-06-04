//! GDELT DOC 2.0 client — the keyless backbone of the data layer.
//!
//! Async, cached (DuckDB), resilient (exponential backoff + non-JSON guard). All network goes through
//! an injected [`HttpFetcher`] so tests use a fixture-backed fetcher (hermetic) and production uses
//! [`ReqwestFetcher`].

use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use chrono::{DateTime, TimeZone, Utc};
use pulse_core::{Article, Corpus, CulturomicsQuery, GeoCell, TimeSeries, TonePoint};
use serde_json::Value;

use crate::errors::DataError;
use crate::normalize::{articles_to_corpus, parse_seendate, to_article};
use crate::query_builder::{build_query, window_params};
use crate::store::Store;

/// A minimal HTTP response (status + body) — all the client needs from a transport.
pub struct HttpResponse {
    pub status: u16,
    pub content_type: String,
    pub body: String,
}

/// Pluggable HTTP transport. The future is `Send` so the client composes in multi-threaded runtimes.
pub trait HttpFetcher {
    fn get(
        &self,
        url: &str,
        params: &[(String, String)],
        user_agent: &str,
    ) -> impl Future<Output = Result<HttpResponse, DataError>> + Send;
}

#[derive(Clone, Debug)]
pub struct GdeltConfig {
    pub doc_api: String,
    pub user_agent: String,
    pub cache_ttl_seconds: i64,
}

impl Default for GdeltConfig {
    fn default() -> Self {
        Self {
            doc_api: "https://api.gdeltproject.org/api/v2/doc/doc".to_string(),
            user_agent: "PULSE/0.1 (culturomics research)".to_string(),
            cache_ttl_seconds: 900,
        }
    }
}

pub struct GdeltDocClient<F: HttpFetcher> {
    http: F,
    store: Store,
    config: GdeltConfig,
    pub last_cache_hit: bool,
}

impl<F: HttpFetcher> GdeltDocClient<F> {
    pub fn new(http: F, store: Store, config: GdeltConfig) -> Self {
        Self {
            http,
            store,
            config,
            last_cache_hit: false,
        }
    }

    /// Access the underlying transport (e.g. to read a test fetcher's call count).
    pub fn fetcher(&self) -> &F {
        &self.http
    }

    /// Access the DuckDB store (response cache + columnar article aggregation).
    pub fn store(&self) -> &Store {
        &self.store
    }

    // ── core fetch (cache → network → guard → cache) ─────────────────────────
    async fn get(&mut self, mut params: Vec<(String, String)>) -> Result<Value, DataError> {
        params.push(("format".to_string(), "json".to_string()));
        let key = Store::cache_key("doc", &params);
        if let Some(v) = self.store.get_json(&key)? {
            self.last_cache_hit = true;
            return Ok(v);
        }
        self.last_cache_hit = false;
        let data = self.fetch(&params).await?;
        // Historical (explicit-window) results are immutable → cache forever; live windows TTL.
        let historical = params
            .iter()
            .any(|(k, _)| k == "startdatetime" || k == "enddatetime");
        let ttl = if historical {
            0
        } else {
            self.config.cache_ttl_seconds
        };
        self.store.put_json(&key, &data, ttl)?;
        Ok(data)
    }

    // Takes `&mut self` (not `&self`) so the future stays `Send`: DuckDB's `Connection` is `Send`
    // but `!Sync`, so a shared `&self` held across `.await` would not be `Send` (axum needs `Send`).
    async fn fetch(&mut self, params: &[(String, String)]) -> Result<Value, DataError> {
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            match self
                .http
                .get(&self.config.doc_api, params, &self.config.user_agent)
                .await
            {
                Err(e) => {
                    if attempt < 3 {
                        sleep_backoff(attempt).await;
                        continue;
                    }
                    return Err(e);
                }
                Ok(resp) => {
                    // 5xx / 429 are transient → retried.
                    if (resp.status >= 500 || resp.status == 429) && attempt < 3 {
                        sleep_backoff(attempt).await;
                        continue;
                    }
                    if resp.status >= 400 {
                        return Err(DataError::Response {
                            status: resp.status,
                            snippet: snippet(&resp.body),
                        });
                    }
                    // GDELT sometimes returns HTML/empty with a 200 on malformed queries → guard.
                    return serde_json::from_str(&resp.body)
                        .map_err(|e| DataError::NonJson(e.to_string()));
                }
            }
        }
    }

    // ── public API ───────────────────────────────────────────────────────────
    pub async fn article_list(&mut self, q: &CulturomicsQuery) -> Result<Vec<Article>, DataError> {
        let mut params = vec![
            ("query".to_string(), build_query(q)?),
            ("mode".to_string(), "ArtList".to_string()),
            ("maxrecords".to_string(), q.max_records.to_string()),
            ("sort".to_string(), "DateDesc".to_string()),
        ];
        params.extend(window_params(&q.window));
        let data = self.get(params).await?;
        let articles = data
            .get("articles")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(articles
            .iter()
            .filter(|a| {
                a.get("url")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
            })
            .map(to_article)
            .collect())
    }

    pub async fn article_list_as_corpus(
        &mut self,
        q: &CulturomicsQuery,
    ) -> Result<Corpus, DataError> {
        let articles = self.article_list(q).await?;
        let ratio = if self.last_cache_hit { 1.0 } else { 0.0 };
        Ok(articles_to_corpus(
            q,
            articles,
            vec!["gdelt_doc:ArtList".to_string()],
            ratio,
            None,
        ))
    }

    pub async fn tone_timeline(
        &mut self,
        q: &CulturomicsQuery,
        smooth: i64,
    ) -> Result<TimeSeries, DataError> {
        let mut params = vec![
            ("query".to_string(), build_query(q)?),
            ("mode".to_string(), "TimelineTone".to_string()),
            ("timelinesmooth".to_string(), smooth.to_string()),
        ];
        params.extend(window_params(&q.window));
        let data = self.get(params).await?;
        Ok(timeline_to_series(&data, "tone_baseline", "1d"))
    }

    pub async fn volume_timeline(&mut self, q: &CulturomicsQuery) -> Result<TimeSeries, DataError> {
        let mut params = vec![
            ("query".to_string(), build_query(q)?),
            ("mode".to_string(), "TimelineVolRaw".to_string()),
        ];
        params.extend(window_params(&q.window));
        let data = self.get(params).await?;
        Ok(timeline_to_series(&data, "volume", "1d"))
    }

    pub async fn country_timeline(
        &mut self,
        q: &CulturomicsQuery,
    ) -> Result<Vec<GeoCell>, DataError> {
        let mut params = vec![
            ("query".to_string(), build_query(q)?),
            ("mode".to_string(), "TimelineSourceCountry".to_string()),
        ];
        params.extend(window_params(&q.window));
        let data = self.get(params).await?;
        let mut cells = Vec::new();
        if let Some(timeline) = data.get("timeline").and_then(Value::as_array) {
            for series in timeline {
                let label = series
                    .get("series")
                    .and_then(Value::as_str)
                    .or_else(|| series.get("name").and_then(Value::as_str))
                    .unwrap_or("?");
                let total: i64 = series
                    .get("data")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .map(|p| p.get("value").and_then(Value::as_i64).unwrap_or(0))
                            .sum()
                    })
                    .unwrap_or(0);
                if total > 0 {
                    cells.push(GeoCell::new(label, total));
                }
            }
        }
        cells.sort_by(|a, b| b.volume.cmp(&a.volume));
        Ok(cells)
    }
}

fn epoch() -> DateTime<Utc> {
    Utc.timestamp_opt(0, 0).unwrap()
}

fn snippet(body: &str) -> String {
    body.chars().take(200).collect()
}

async fn sleep_backoff(attempt: u32) {
    let secs = (0.5_f64 * 2f64.powi(attempt as i32 - 1)).min(8.0);
    tokio::time::sleep(Duration::from_secs_f64(secs)).await;
}

/// Parse a DOC `Timeline*` JSON (`{"timeline":[{"data":[{date,value}]}]}`) into a TimeSeries.
fn timeline_to_series(data: &Value, metric: &str, bucket: &str) -> TimeSeries {
    let points_data = data
        .get("timeline")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|s| s.get("data"))
        .and_then(Value::as_array);
    let mut points = Vec::new();
    if let Some(arr) = points_data {
        for p in arr {
            let t = p
                .get("date")
                .and_then(Value::as_str)
                .and_then(parse_seendate)
                .unwrap_or_else(epoch);
            if metric == "volume" {
                let vol = p.get("value").and_then(Value::as_i64).unwrap_or(0);
                points.push(TonePoint::new(t, vol));
            } else {
                let tb = p.get("value").and_then(Value::as_f64);
                points.push(TonePoint::new(t, 0).with_baseline(tb));
            }
        }
    }
    points.sort_by(|a, b| a.t.cmp(&b.t));
    TimeSeries::new(vec![metric.to_string()], bucket, points)
}

// ── transports ──────────────────────────────────────────────────────────────

/// Production transport over `reqwest` (rustls TLS, no system OpenSSL dependency).
pub struct ReqwestFetcher {
    client: reqwest::Client,
}

impl ReqwestFetcher {
    pub fn new() -> Result<Self, DataError> {
        let client = reqwest::Client::builder()
            .build()
            .map_err(|e| DataError::Http(e.to_string()))?;
        Ok(Self { client })
    }
}

impl HttpFetcher for ReqwestFetcher {
    async fn get(
        &self,
        url: &str,
        params: &[(String, String)],
        user_agent: &str,
    ) -> Result<HttpResponse, DataError> {
        let resp = self
            .client
            .get(url)
            .query(params)
            .header(reqwest::header::USER_AGENT, user_agent)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| DataError::Http(e.to_string()))?;
        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body = resp
            .text()
            .await
            .map_err(|e| DataError::Http(e.to_string()))?;
        Ok(HttpResponse {
            status,
            content_type,
            body,
        })
    }
}

/// Hermetic transport that serves recorded fixtures by GDELT `mode`. Used by tests and by
/// `pulsectl --fixtures`. Counts calls so cache behavior can be asserted.
pub struct FixtureFetcher {
    dir: PathBuf,
    error_mode: Option<String>,
    calls: AtomicUsize,
}

impl FixtureFetcher {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            error_mode: None,
            calls: AtomicUsize::new(0),
        }
    }

    /// Make the given mode return the recorded HTML error page (a 200 with non-JSON body).
    pub fn with_error_mode(mut self, mode: impl Into<String>) -> Self {
        self.error_mode = Some(mode.into());
        self
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl HttpFetcher for FixtureFetcher {
    async fn get(
        &self,
        _url: &str,
        params: &[(String, String)],
        _user_agent: &str,
    ) -> Result<HttpResponse, DataError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mode = params
            .iter()
            .find(|(k, _)| k == "mode")
            .map(|(_, v)| v.as_str())
            .unwrap_or("ArtList");
        if self.error_mode.as_deref() == Some(mode) {
            let body = std::fs::read_to_string(self.dir.join("error.html"))?;
            return Ok(HttpResponse {
                status: 200,
                content_type: "text/html".into(),
                body,
            });
        }
        let file = match mode {
            "TimelineTone" => "timelinetone_sahel.json",
            "TimelineVolRaw" => "timelinevol_sahel.json",
            "TimelineSourceCountry" => "timelinesourcecountry_sahel.json",
            _ => "artlist_sahel.json",
        };
        let body = std::fs::read_to_string(self.dir.join(file))?;
        Ok(HttpResponse {
            status: 200,
            content_type: "application/json".into(),
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gdelt")
    }

    fn client() -> GdeltDocClient<FixtureFetcher> {
        GdeltDocClient::new(
            FixtureFetcher::new(fix_dir()),
            Store::memory().unwrap(),
            GdeltConfig::default(),
        )
    }

    fn q() -> CulturomicsQuery {
        CulturomicsQuery::new("Sahel stability").with_keywords(["Sahel", "coup"])
    }

    #[tokio::test]
    async fn article_list_parses_and_skips_urlless() {
        let mut c = client();
        let arts = c.article_list(&q()).await.unwrap();
        assert_eq!(arts.len(), 5); // 6 records, 1 has empty url → skipped
        assert!(arts.iter().all(|a| !a.url.is_empty() && !a.id.is_empty()));
        assert_eq!(arts[0].seendate.unwrap().format("%Y").to_string(), "2026");
        assert!(arts.iter().any(|a| a.language == "fra"));
    }

    #[tokio::test]
    async fn cache_hit_on_second_identical_call() {
        let mut c = client();
        c.article_list(&q()).await.unwrap();
        assert_eq!(c.fetcher().calls(), 1);
        assert!(!c.last_cache_hit);
        c.article_list(&q()).await.unwrap(); // identical → served from DuckDB cache
        assert_eq!(c.fetcher().calls(), 1);
        assert!(c.last_cache_hit);
    }

    #[tokio::test]
    async fn corpus_carries_sample_and_cache_ratio() {
        let mut c = client();
        let corpus = c.article_list_as_corpus(&q()).await.unwrap();
        assert_eq!(corpus.cache_hit_ratio, 0.0);
        assert_eq!(corpus.sample_ids.len(), corpus.articles.len());
        assert_eq!(corpus.sources, vec!["gdelt_doc:ArtList"]);
        let corpus2 = c.article_list_as_corpus(&q()).await.unwrap();
        assert_eq!(corpus2.cache_hit_ratio, 1.0);
    }

    #[tokio::test]
    async fn tone_timeline_monotonic_with_baseline() {
        let mut c = client();
        let ts = c.tone_timeline(&q(), 5).await.unwrap();
        assert_eq!(ts.metric_keys, vec!["tone_baseline"]);
        let times: Vec<_> = ts.points.iter().map(|p| p.t).collect();
        let mut sorted = times.clone();
        sorted.sort();
        assert_eq!(times, sorted);
        assert!((ts.points[2].tone_baseline.unwrap() - (-4.8)).abs() < 1e-9);
        assert!(ts.points.iter().all(|p| p.volume == 0));
    }

    #[tokio::test]
    async fn volume_timeline_counts() {
        let mut c = client();
        let ts = c.volume_timeline(&q()).await.unwrap();
        assert_eq!(ts.metric_keys, vec!["volume"]);
        assert_eq!(
            ts.points.iter().map(|p| p.volume).collect::<Vec<_>>(),
            vec![120, 185, 240, 160]
        );
    }

    #[tokio::test]
    async fn country_timeline_aggregates_and_sorts() {
        let mut c = client();
        let cells = c.country_timeline(&q()).await.unwrap();
        assert_eq!(cells[0].country_code, "Mali");
        assert_eq!(cells[0].volume, 120); // 50 + 70, top
        assert_eq!(
            cells
                .iter()
                .map(|c| c.country_code.clone())
                .collect::<Vec<_>>(),
            vec!["Mali", "France", "United States"]
        );
    }

    #[tokio::test]
    async fn non_json_response_is_gdelt_error() {
        let mut c = GdeltDocClient::new(
            FixtureFetcher::new(fix_dir()).with_error_mode("ArtList"),
            Store::memory().unwrap(),
            GdeltConfig::default(),
        );
        let err = c.article_list(&q()).await.unwrap_err();
        assert!(matches!(err, DataError::NonJson(_)));
    }
}
