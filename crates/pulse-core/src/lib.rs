//! PULSE canonical domain models — the lingua franca every layer speaks.
//!
//! Plain `serde` structs: deterministic, validation at the boundaries, JSON-clean for the UI and
//! the LLM agents.

mod corpus;
mod query;
mod temporal;
mod tone;

pub use corpus::{make_article_id, Article, Corpus, Entity, LanguageShare, Location};
pub use query::{CulturomicsQuery, Domain, TimeWindow};
pub use temporal::{Anomaly, Forecast, GeoCell, TimeSeries, TonePoint};
pub use tone::EmotionVector;

/// Lowercase hex SHA-1 of `s`.
pub fn sha1_hex(s: &str) -> String {
    use sha1::{Digest, Sha1};
    let mut hasher = Sha1::new();
    hasher.update(s.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
