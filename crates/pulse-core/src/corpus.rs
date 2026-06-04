//! Corpus models — normalized news documents.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::query::CulturomicsQuery;

/// Stable content-hash id for dedup/cache:
/// `sha1("{url}|{title}|{seendate}")` over the *raw* seendate string.
pub fn make_article_id(url: &str, title: &str, seendate: &str) -> String {
    crate::sha1_hex(&format!("{url}|{title}|{seendate}"))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Location {
    pub name: String,
    #[serde(default)]
    pub country_code: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default)]
    pub adm1: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub name: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub salience: f64,
}

fn default_kind() -> String {
    "unknown".to_string()
}

/// One normalized news document (from GDELT DOC/GKG or Search grounding).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Article {
    pub id: String,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub domain_source: Option<String>,
    #[serde(default = "default_eng")]
    pub language: String,
    #[serde(default)]
    pub source_country: Option<String>,
    #[serde(default)]
    pub seendate: Option<DateTime<Utc>>,
    #[serde(default)]
    pub snippet: Option<String>,
    #[serde(default)]
    pub image_url: Option<String>,
    /// GDELT AvgTone dictionary baseline, range ~[-100,100], usually [-10,10].
    #[serde(default)]
    pub gdelt_tone: Option<f64>,
    #[serde(default)]
    pub locations: Vec<Location>,
    #[serde(default)]
    pub entities: Vec<Entity>,
    #[serde(default)]
    pub themes: Vec<String>,
}

fn default_eng() -> String {
    "eng".to_string()
}

impl Article {
    /// Minimal article with PULSE defaults (language `eng`); set other fields after.
    pub fn new(id: impl Into<String>, url: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            title: title.into(),
            domain_source: None,
            language: default_eng(),
            source_country: None,
            seendate: None,
            snippet: None,
            image_url: None,
            gdelt_tone: None,
            locations: Vec::new(),
            entities: Vec::new(),
            themes: Vec::new(),
        }
    }
}

/// Result of retrieval: full set for math, plus a capped sample for LLM passes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Corpus {
    pub query: CulturomicsQuery,
    pub articles: Vec<Article>,
    #[serde(default)]
    pub sample_ids: Vec<String>,
    pub fetched_at: DateTime<Utc>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub cache_hit_ratio: f64,
}

/// Share of coverage in one language (the "100+ languages" cross-lingual signal).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LanguageShare {
    pub language: String,
    pub count: i64,
    #[serde(default)]
    pub share: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn article_id_is_stable_and_hex() {
        let id = make_article_id("https://x/1", "Title", "20260601T120000Z");
        assert_eq!(id.len(), 40);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        // deterministic
        assert_eq!(
            id,
            make_article_id("https://x/1", "Title", "20260601T120000Z")
        );
        assert_ne!(
            id,
            make_article_id("https://x/2", "Title", "20260601T120000Z")
        );
    }

    #[test]
    fn article_roundtrips_through_json() {
        let mut a = Article::new("a1", "https://x/1", "t");
        a.gdelt_tone = Some(-4.0);
        a.source_country = Some("Mali".to_string());
        let s = serde_json::to_string(&a).unwrap();
        let back: Article = serde_json::from_str(&s).unwrap();
        assert_eq!(a, back);
    }
}
