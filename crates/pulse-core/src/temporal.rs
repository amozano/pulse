//! Time-series, geo & forecast models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::tone::EmotionVector;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TonePoint {
    pub t: DateTime<Utc>,
    #[serde(default)]
    pub volume: i64,
    #[serde(default)]
    pub tone_baseline: Option<f64>,
    #[serde(default)]
    pub tone_cognitive: Option<f64>,
    #[serde(default)]
    pub emotion: Option<EmotionVector>,
}

impl TonePoint {
    pub fn new(t: DateTime<Utc>, volume: i64) -> Self {
        Self {
            t,
            volume,
            tone_baseline: None,
            tone_cognitive: None,
            emotion: None,
        }
    }

    pub fn with_baseline(mut self, baseline: Option<f64>) -> Self {
        self.tone_baseline = baseline;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anomaly {
    pub t: DateTime<Utc>,
    /// spike | drop | changepoint
    pub kind: String,
    /// volume | tone_baseline | tone_cognitive | fear | ...
    pub metric: String,
    pub zscore: f64,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeSeries {
    pub metric_keys: Vec<String>,
    #[serde(default = "default_bucket")]
    pub bucket: String,
    pub points: Vec<TonePoint>,
    #[serde(default)]
    pub anomalies: Vec<Anomaly>,
}

fn default_bucket() -> String {
    "1d".to_string()
}

impl TimeSeries {
    pub fn new(
        metric_keys: Vec<String>,
        bucket: impl Into<String>,
        points: Vec<TonePoint>,
    ) -> Self {
        Self {
            metric_keys,
            bucket: bucket.into(),
            points,
            anomalies: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeoCell {
    pub country_code: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub volume: i64,
    #[serde(default)]
    pub tone_baseline: Option<f64>,
    #[serde(default)]
    pub tone_cognitive: Option<f64>,
    #[serde(default)]
    pub dominant_emotion: Option<String>,
}

impl GeoCell {
    pub fn new(country_code: impl Into<String>, volume: i64) -> Self {
        Self {
            country_code: country_code.into(),
            name: None,
            volume,
            tone_baseline: None,
            tone_cognitive: None,
            dominant_emotion: None,
        }
    }
}

/// Risk signal WITH explicit uncertainty (never a bare prediction).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    pub horizon: String,
    pub instability_risk: f64,
    /// escalating | de-escalating | stable | uncertain
    pub direction: String,
    pub drivers: Vec<String>,
    pub confidence: f64,
    pub method: String,
    #[serde(default)]
    pub caveats: Vec<String>,
    #[serde(default)]
    pub scenarios: Vec<String>,
}
