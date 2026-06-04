//! Query & request models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Domain {
    #[default]
    Geopolitics,
    Trade,
    Conservation,
    Health,
    Elections,
    Custom,
}

/// Inclusive UTC window. Either explicit `start`/`end` OR a relative `timespan` (e.g. "7d").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TimeWindow {
    #[serde(default)]
    pub start: Option<DateTime<Utc>>,
    #[serde(default)]
    pub end: Option<DateTime<Utc>>,
    #[serde(default)]
    pub timespan: Option<String>,
}

impl TimeWindow {
    /// A relative window, e.g. `TimeWindow::span("7d")`.
    pub fn span(timespan: impl Into<String>) -> Self {
        Self {
            start: None,
            end: None,
            timespan: Some(timespan.into()),
        }
    }
}

/// The single entry object for a request (produced from NL by the supervisor agent).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CulturomicsQuery {
    pub topic: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub region: Vec<String>,
    #[serde(default = "default_languages")]
    pub languages: Vec<String>,
    #[serde(default = "default_window")]
    pub window: TimeWindow,
    #[serde(default)]
    pub domain: Domain,
    #[serde(default = "default_max_records")]
    pub max_records: u32,
}

fn default_languages() -> Vec<String> {
    vec!["eng".to_string()]
}
fn default_window() -> TimeWindow {
    TimeWindow::span("7d")
}
fn default_max_records() -> u32 {
    75
}

impl CulturomicsQuery {
    /// A query for `topic` with PULSE's defaults (eng, 7d window, geopolitics, 75 records).
    pub fn new(topic: impl Into<String>) -> Self {
        Self {
            topic: topic.into(),
            keywords: Vec::new(),
            region: Vec::new(),
            languages: default_languages(),
            window: default_window(),
            domain: Domain::default(),
            max_records: default_max_records(),
        }
    }

    pub fn with_keywords<I, S>(mut self, keywords: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_languages<I, S>(mut self, languages: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.languages = languages.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_region<I, S>(mut self, region: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.region = region.into_iter().map(Into::into).collect();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_defaults() {
        let q = CulturomicsQuery::new("Sahel stability");
        assert_eq!(q.languages, vec!["eng"]);
        assert_eq!(q.max_records, 75);
        assert_eq!(q.domain, Domain::Geopolitics);
        assert_eq!(q.window.timespan.as_deref(), Some("7d"));
    }

    #[test]
    fn domain_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&Domain::Geopolitics).unwrap(),
            "\"geopolitics\""
        );
        assert_eq!(
            serde_json::from_str::<Domain>("\"trade\"").unwrap(),
            Domain::Trade
        );
    }
}
