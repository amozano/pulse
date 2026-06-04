//! Build GDELT DOC 2.0 request params from a CulturomicsQuery.
//! Pure, deterministic, network-free → fully unit-testable.

use pulse_core::{CulturomicsQuery, TimeWindow};

use crate::errors::DataError;

fn lang_token(code: &str) -> String {
    let c = code.to_lowercase();
    let mapped = match c.as_str() {
        "fra" | "fr" => "french",
        "ara" | "ar" => "arabic",
        "spa" | "es" => "spanish",
        "rus" | "ru" => "russian",
        "zho" | "zh" | "cmn" => "chinese",
        "deu" | "de" => "german",
        "por" | "pt" => "portuguese",
        "fas" | "fa" => "persian",
        "ukr" | "uk" => "ukrainian",
        _ => return c,
    };
    mapped.to_string()
}

fn is_english(code: &str) -> bool {
    matches!(code.to_lowercase().as_str(), "eng" | "en" | "english")
}

fn quote_if_needed(term: &str) -> String {
    let term = term.trim();
    if term.contains(' ') && !term.starts_with('"') {
        format!("\"{term}\"")
    } else {
        term.to_string()
    }
}

fn looks_like_country_code(value: &str) -> bool {
    value.len() == 2 && value.chars().all(|c| c.is_alphabetic())
}

/// Compose the DOC `query` string. Errors with `EmptyQuery` if it would be empty (a DOC gotcha).
pub fn build_query(q: &CulturomicsQuery) -> Result<String, DataError> {
    let source: Vec<String> = if q.keywords.is_empty() {
        vec![q.topic.clone()]
    } else {
        q.keywords.clone()
    };
    let terms: Vec<String> = source
        .into_iter()
        .filter(|k| !k.trim().is_empty())
        .collect();
    if terms.is_empty() {
        return Err(DataError::EmptyQuery);
    }

    let quoted: Vec<String> = terms.iter().map(|t| quote_if_needed(t)).collect();
    let mut parts: Vec<String> = vec![if quoted.len() == 1 {
        quoted[0].clone()
    } else {
        format!("({})", quoted.join(" OR "))
    }];

    let langs: Vec<&String> = q
        .languages
        .iter()
        .filter(|l| !l.is_empty() && !is_english(l))
        .collect();
    if !langs.is_empty() {
        let inner = langs
            .iter()
            .map(|l| format!("sourcelang:{}", lang_token(l)))
            .collect::<Vec<_>>()
            .join(" OR ");
        parts.push(format!("({inner})"));
    }

    let regions: Vec<&String> = q
        .region
        .iter()
        .filter(|r| looks_like_country_code(r))
        .collect();
    if !regions.is_empty() {
        let inner = regions
            .iter()
            .map(|r| format!("sourcecountry:{}", r.to_uppercase()))
            .collect::<Vec<_>>()
            .join(" OR ");
        parts.push(format!("({inner})"));
    }

    Ok(parts.join(" ").trim().to_string())
}

/// Emit either explicit startdatetime/enddatetime (preferred for backtests) or a timespan.
/// All times are UTC, formatted `YYYYMMDDHHMMSS` as GDELT requires.
pub fn window_params(window: &TimeWindow) -> Vec<(String, String)> {
    if window.start.is_some() || window.end.is_some() {
        let mut out = Vec::new();
        if let Some(s) = window.start {
            out.push((
                "startdatetime".to_string(),
                s.format("%Y%m%d%H%M%S").to_string(),
            ));
        }
        if let Some(e) = window.end {
            out.push((
                "enddatetime".to_string(),
                e.format("%Y%m%d%H%M%S").to_string(),
            ));
        }
        out
    } else {
        let span = window.timespan.clone().unwrap_or_else(|| "7d".to_string());
        vec![("timespan".to_string(), span)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    #[test]
    fn single_keyword_no_filters() {
        let q = CulturomicsQuery::new("Sahel stability").with_keywords(["Sahel"]);
        assert_eq!(build_query(&q).unwrap(), "Sahel");
    }

    #[test]
    fn multi_keyword_and_lang_and_region() {
        let q = CulturomicsQuery::new("t")
            .with_keywords(["Sahel", "coup d'etat"])
            .with_languages(["eng", "fra"])
            .with_region(["ML"]);
        // "coup d'etat" has a space → quoted; english dropped; fra → french; ML → sourcecountry.
        assert_eq!(
            build_query(&q).unwrap(),
            "(Sahel OR \"coup d'etat\") (sourcelang:french) (sourcecountry:ML)"
        );
    }

    #[test]
    fn empty_query_errors() {
        let q = CulturomicsQuery::new("   ").with_keywords::<[&str; 0], &str>([]);
        assert!(matches!(build_query(&q), Err(DataError::EmptyQuery)));
    }

    #[test]
    fn window_timespan_default_and_explicit() {
        let q = CulturomicsQuery::new("t");
        assert_eq!(
            window_params(&q.window),
            vec![("timespan".to_string(), "7d".to_string())]
        );

        let w = TimeWindow {
            start: Some(Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap()),
            ..Default::default()
        };
        assert_eq!(
            window_params(&w),
            vec![("startdatetime".to_string(), "20260601000000".to_string())]
        );
    }
}
