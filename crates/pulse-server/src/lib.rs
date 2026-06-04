//! PULSE serving layer — an `axum` HTTP/SSE API over the analysis pipeline.
//!
//! Routes:
//! - `GET  /healthz`         — liveness.
//! - `POST /api/run`         — body is a `CulturomicsQuery`; returns an `AnalysisReport` (JSON).
//! - `GET  /api/run/stream`  — `?topic=&keywords=&languages=&timespan=` → Server-Sent Events.
//!
//! State is held in [`AppState`]; ingestion reads from a [`Source`] (recorded fixtures for hermetic
//! runs, or live GDELT). The agent-trace SSE becomes fine-grained when the agent layer lands;
//! today the stream emits coarse status + the final report.

use std::convert::Infallible;
use std::time::Duration;

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use futures::stream::{self, Stream};
use serde::Deserialize;
use serde_json::json;
use tower_http::{timeout::TimeoutLayer, trace::TraceLayer};

use pulse_core::{CulturomicsQuery, TimeWindow};
use pulse_pipeline::{analyze_with_source, AnalysisReport, DataError, Source};

/// Shared application state.
#[derive(Clone)]
pub struct AppState {
    pub source: Source,
}

impl AppState {
    pub fn new(source: Source) -> Self {
        Self { source }
    }
}

/// Build the router with middleware (request tracing + a request timeout).
pub fn app(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/run", post(run))
        .route("/api/run/stream", get(run_stream))
        .layer(TraceLayer::new_for_http())
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(60),
        ))
        .with_state(state)
}

async fn healthz() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "service": "pulse-server" }))
}

/// `POST /api/run` — run the pipeline for a posted `CulturomicsQuery`.
async fn run(
    State(state): State<AppState>,
    Json(query): Json<CulturomicsQuery>,
) -> Result<Json<AnalysisReport>, ApiError> {
    let report = analyze_with_source(&state.source, &query).await?;
    Ok(Json(report))
}

#[derive(Debug, Deserialize)]
struct StreamParams {
    topic: String,
    #[serde(default)]
    keywords: Option<String>,
    #[serde(default)]
    languages: Option<String>,
    #[serde(default)]
    timespan: Option<String>,
}

/// `GET /api/run/stream` — run the pipeline and stream the result as Server-Sent Events.
async fn run_stream(
    State(state): State<AppState>,
    Query(params): Query<StreamParams>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut query = CulturomicsQuery::new(&params.topic);
    if let Some(k) = &params.keywords {
        query.keywords = split_csv(k);
    }
    if let Some(l) = &params.languages {
        query.languages = split_csv(l);
    }
    if let Some(ts) = &params.timespan {
        query.window = TimeWindow::span(ts.clone());
    }

    let events: Vec<Event> = match analyze_with_source(&state.source, &query).await {
        Ok(report) => vec![
            Event::default().event("status").data("analyzing"),
            Event::default()
                .event("report")
                .json_data(&report)
                .unwrap_or_else(|e| {
                    Event::default()
                        .event("error")
                        .data(format!("serialize: {e}"))
                }),
            Event::default().event("done").data("ok"),
        ],
        Err(e) => vec![Event::default().event("error").data(e.to_string())],
    };

    let body = stream::iter(events.into_iter().map(Ok::<Event, Infallible>));
    Sse::new(body).keep_alive(KeepAlive::default())
}

fn split_csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect()
}

/// Maps a pipeline error to a 502 with a JSON body.
struct ApiError(DataError);

impl From<DataError> for ApiError {
    fn from(e: DataError) -> Self {
        ApiError(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let msg = self.0.to_string();
        tracing::error!(error = %msg, "pipeline request failed");
        (StatusCode::BAD_GATEWAY, Json(json!({ "error": msg }))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use tower::ServiceExt; // for `oneshot`

    fn test_app() -> Router {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gdelt");
        app(AppState::new(Source::Fixtures(dir)))
    }

    #[tokio::test]
    async fn healthz_ok() {
        let resp = test_app()
            .oneshot(
                Request::builder()
                    .uri("/healthz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["status"], "ok");
    }

    #[tokio::test]
    async fn run_returns_report() {
        let q = CulturomicsQuery::new("Sahel stability").with_keywords(["Sahel", "coup"]);
        let req = Request::builder()
            .method("POST")
            .uri("/api/run")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&q).unwrap()))
            .unwrap();
        let resp = test_app().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let report: AnalysisReport = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(report.corpus.articles, 5);
        assert_eq!(report.geo[0].country_code, "Mali");
        assert_eq!(report.forecast.unwrap().direction, "escalating");
    }

    #[tokio::test]
    async fn stream_emits_sse() {
        let req = Request::builder()
            .uri("/api/run/stream?topic=Sahel%20stability&keywords=Sahel,coup")
            .body(Body::empty())
            .unwrap();
        let resp = test_app().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let ct = resp
            .headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap();
        assert!(ct.starts_with("text/event-stream"), "content-type was {ct}");
        let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("report"));
        assert!(text.contains("Mali"));
        assert!(text.contains("done"));
    }
}
