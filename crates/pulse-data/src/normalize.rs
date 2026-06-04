//! Normalize raw GDELT payloads into canonical models.
//! Pure, deterministic, network-free.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use pulse_core::{make_article_id, Article, Corpus, CulturomicsQuery};
use serde_json::Value;

/// Parse GDELT timestamps to tz-aware UTC. Handles DOC ArtList `YYYYMMDDTHHMMSSZ`, the bare
/// `YYYYMMDDHHMMSS`, and ISO `YYYY-MM-DDTHH:MM:SSZ`. None on empty/unparseable input.
pub fn parse_seendate(value: &str) -> Option<DateTime<Utc>> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    for fmt in ["%Y%m%dT%H%M%SZ", "%Y%m%d%H%M%S", "%Y-%m-%dT%H:%M:%SZ"] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(v, fmt) {
            return Some(Utc.from_utc_datetime(&ndt));
        }
    }
    None
}

fn norm_lang(raw: Option<&str>) -> String {
    let r = raw.unwrap_or("").trim().to_lowercase();
    if r.is_empty() {
        return "eng".to_string();
    }
    let mapped = match r.as_str() {
        "english" => "eng",
        "french" => "fra",
        "arabic" => "ara",
        "spanish" => "spa",
        "russian" => "rus",
        "chinese" => "zho",
        "german" => "deu",
        "portuguese" => "por",
        "persian" => "fas",
        "ukrainian" => "ukr",
        _ => {
            return if r.chars().count() > 3 {
                r.chars().take(3).collect()
            } else {
                r
            }
        }
    };
    mapped.to_string()
}

/// Map one DOC ArtList record (or a Search-grounding dict) to a canonical Article.
pub fn to_article(raw: &Value) -> Article {
    // Treat empty strings as absent.
    let get = |k: &str| raw.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());

    let url = get("url").or_else(|| get("url_mobile")).unwrap_or("");
    let title = get("title").unwrap_or("");
    let seendate_raw = get("seendate").or_else(|| get("seenDate")).unwrap_or("");

    let mut a = Article::new(make_article_id(url, title, seendate_raw), url, title);
    a.domain_source = get("domain").map(str::to_string);
    a.language = norm_lang(get("language"));
    a.source_country = get("sourcecountry")
        .or_else(|| get("sourceCountry"))
        .map(str::to_string);
    a.seendate = parse_seendate(seendate_raw);
    a.snippet = get("snippet")
        .or_else(|| get("excerpt"))
        .map(str::to_string);
    a.image_url = get("socialimage")
        .or_else(|| get("image"))
        .map(str::to_string);
    a
}

/// Pick a representative LLM sample: round-robin across publishers (by domain), capped at `k`.
/// Deterministic and dedups identical ids; preserves first-seen domain order.
pub fn select_sample_ids(articles: &[Article], k: usize) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let mut by_domain: HashMap<String, Vec<String>> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    for a in articles {
        if !seen.insert(a.id.clone()) {
            continue;
        }
        let dom = a.domain_source.clone().unwrap_or_else(|| "?".to_string());
        if !by_domain.contains_key(&dom) {
            order.push(dom.clone());
        }
        by_domain.entry(dom).or_default().push(a.id.clone());
    }

    let mut sample = Vec::new();
    let mut progress = true;
    while sample.len() < k && progress {
        progress = false;
        for dom in &order {
            if let Some(ids) = by_domain.get_mut(dom) {
                if !ids.is_empty() {
                    sample.push(ids.remove(0));
                    progress = true;
                    if sample.len() >= k {
                        break;
                    }
                }
            }
        }
    }
    sample
}

pub fn articles_to_corpus(
    query: &CulturomicsQuery,
    articles: Vec<Article>,
    sources: Vec<String>,
    cache_hit_ratio: f64,
    fetched_at: Option<DateTime<Utc>>,
) -> Corpus {
    let k = (query.max_records as usize).min(40);
    let sample_ids = select_sample_ids(&articles, k);
    Corpus {
        query: query.clone(),
        articles,
        sample_ids,
        fetched_at: fetched_at.unwrap_or_else(Utc::now),
        sources,
        cache_hit_ratio,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_seendate_formats() {
        assert_eq!(
            parse_seendate("20260601T120000Z")
                .unwrap()
                .format("%Y-%m-%d %H:%M")
                .to_string(),
            "2026-06-01 12:00"
        );
        assert_eq!(
            parse_seendate("20260601120000")
                .unwrap()
                .format("%Y")
                .to_string(),
            "2026"
        );
        assert!(parse_seendate("").is_none());
        assert!(parse_seendate("not-a-date").is_none());
    }

    #[test]
    fn to_article_maps_and_normalizes_language() {
        let raw = json!({
            "url": "https://lemonde.example/a", "title": "Le Sahel",
            "seendate": "20260601T133000Z", "domain": "lemonde.example",
            "language": "French", "sourcecountry": "France"
        });
        let a = to_article(&raw);
        assert_eq!(a.language, "fra");
        assert_eq!(a.source_country.as_deref(), Some("France"));
        assert_eq!(a.seendate.unwrap().format("%Y").to_string(), "2026");
        assert_eq!(a.id.len(), 40);
    }

    #[test]
    fn select_sample_round_robins_by_domain() {
        let mut a1 = Article::new("1", "u1", "t");
        a1.domain_source = Some("d1".into());
        let mut a2 = Article::new("2", "u2", "t");
        a2.domain_source = Some("d1".into());
        let mut a3 = Article::new("3", "u3", "t");
        a3.domain_source = Some("d2".into());
        // d1=[1,2], d2=[3] → round-robin: 1, 3, 2
        assert_eq!(select_sample_ids(&[a1, a2, a3], 40), vec!["1", "3", "2"]);
    }
}
