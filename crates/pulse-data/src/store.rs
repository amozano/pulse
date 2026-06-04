//! Local DuckDB store: raw-response cache + columnar article table.
//!
//! Two jobs: (1) cache GDELT responses keyed by request hash with TTL-by-window; (2) persist
//! normalized Articles columnar so time/geo aggregation is SQL (`time_bucket`), not host-language loops.

use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use duckdb::{params, Connection};
use pulse_core::{Article, GeoCell, TimeSeries, TonePoint};
use serde_json::Value;

use crate::errors::DataError;

pub struct Store {
    con: Connection,
}

fn bucket_interval(bucket: &str) -> &'static str {
    match bucket {
        "15m" => "15 minutes",
        "1h" => "1 hour",
        "1d" => "1 day",
        "1w" => "7 days",
        _ => "1 day",
    }
}

fn now_epoch() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

/// DuckDB `CAST(timestamp AS VARCHAR)` → tz-aware UTC `DateTime` (timestamps are stored UTC-naive).
fn parse_db_timestamp(s: &str) -> DateTime<Utc> {
    for fmt in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Utc.from_utc_datetime(&ndt);
        }
    }
    Utc.timestamp_opt(0, 0).unwrap()
}

impl Store {
    pub fn open(path: &str) -> Result<Self, DataError> {
        let con = if path == ":memory:" {
            Connection::open_in_memory()?
        } else {
            Connection::open(path)?
        };
        let store = Self { con };
        store.migrate()?;
        Ok(store)
    }

    pub fn memory() -> Result<Self, DataError> {
        Self::open(":memory:")
    }

    fn migrate(&self) -> Result<(), DataError> {
        self.con.execute_batch(
            "CREATE TABLE IF NOT EXISTS cache (
                key VARCHAR PRIMARY KEY,
                payload VARCHAR,
                fetched_at DOUBLE,
                ttl_seconds INTEGER
            );
            CREATE TABLE IF NOT EXISTS articles (
                run_id VARCHAR,
                id VARCHAR,
                url VARCHAR,
                title VARCHAR,
                domain_source VARCHAR,
                language VARCHAR,
                source_country VARCHAR,
                seendate TIMESTAMP,
                gdelt_tone DOUBLE,
                PRIMARY KEY (run_id, id)
            );",
        )?;
        Ok(())
    }

    /// Deterministic, order-independent cache key (sorted params).
    pub fn cache_key(kind: &str, params: &[(String, String)]) -> String {
        let mut sorted: Vec<&(String, String)> = params.iter().collect();
        sorted.sort();
        let canonical = sorted
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        pulse_core::sha1_hex(&format!("{kind}|{canonical}"))
    }

    // ── cache ──────────────────────────────────────────────────────────────
    pub fn get_json(&self, key: &str) -> Result<Option<Value>, DataError> {
        let mut stmt = self
            .con
            .prepare("SELECT payload, fetched_at, ttl_seconds FROM cache WHERE key = ?")?;
        let mut rows = stmt.query(params![key])?;
        match rows.next()? {
            None => Ok(None),
            Some(row) => {
                let payload: String = row.get(0)?;
                let fetched_at: f64 = row.get(1)?;
                let ttl: i64 = row.get(2)?;
                if ttl > 0 && (now_epoch() - fetched_at) > ttl as f64 {
                    return Ok(None); // expired
                }
                Ok(Some(serde_json::from_str(&payload)?))
            }
        }
    }

    pub fn put_json(&self, key: &str, data: &Value, ttl_seconds: i64) -> Result<(), DataError> {
        let payload = serde_json::to_string(data)?;
        self.put_cache_raw(key, &payload, now_epoch(), ttl_seconds)
    }

    /// Insert a cache row with an explicit `fetched_at` (used for TTL tests / backfills).
    pub fn put_cache_raw(
        &self,
        key: &str,
        payload: &str,
        fetched_at: f64,
        ttl_seconds: i64,
    ) -> Result<(), DataError> {
        self.con.execute(
            "INSERT INTO cache VALUES (?, ?, ?, ?)
             ON CONFLICT (key) DO UPDATE SET
                payload = excluded.payload,
                fetched_at = excluded.fetched_at,
                ttl_seconds = excluded.ttl_seconds",
            params![key, payload, fetched_at, ttl_seconds],
        )?;
        Ok(())
    }

    // ── articles ───────────────────────────────────────────────────────────
    pub fn upsert_articles(&self, run_id: &str, articles: &[Article]) -> Result<usize, DataError> {
        if articles.is_empty() {
            return Ok(0);
        }
        let mut stmt = self.con.prepare(
            "INSERT INTO articles
                (run_id, id, url, title, domain_source, language, source_country, seendate, gdelt_tone)
             VALUES (?, ?, ?, ?, ?, ?, ?, CAST(? AS TIMESTAMP), ?)
             ON CONFLICT (run_id, id) DO UPDATE SET
                url = excluded.url, title = excluded.title,
                domain_source = excluded.domain_source, language = excluded.language,
                source_country = excluded.source_country, seendate = excluded.seendate,
                gdelt_tone = excluded.gdelt_tone",
        )?;
        for a in articles {
            let seendate_str: Option<String> = a
                .seendate
                .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string());
            stmt.execute(params![
                run_id,
                a.id,
                a.url,
                a.title,
                a.domain_source,
                a.language,
                a.source_country,
                seendate_str,
                a.gdelt_tone,
            ])?;
        }
        Ok(articles.len())
    }

    pub fn aggregate_timeseries(
        &self,
        run_id: &str,
        bucket: &str,
    ) -> Result<TimeSeries, DataError> {
        let interval = bucket_interval(bucket);
        let sql = format!(
            "SELECT CAST(time_bucket(INTERVAL '{interval}', seendate) AS VARCHAR) AS t,
                    count(*) AS volume,
                    avg(gdelt_tone) AS tone_baseline
             FROM (SELECT DISTINCT id, seendate, gdelt_tone FROM articles WHERE run_id = ?)
             WHERE seendate IS NOT NULL
             GROUP BY 1 ORDER BY 1"
        );
        let mut stmt = self.con.prepare(&sql)?;
        let mut rows = stmt.query(params![run_id])?;
        let mut points = Vec::new();
        while let Some(row) = rows.next()? {
            let t_str: String = row.get(0)?;
            let volume: i64 = row.get(1)?;
            let tone_baseline: Option<f64> = row.get(2)?;
            points.push(
                TonePoint::new(parse_db_timestamp(&t_str), volume).with_baseline(tone_baseline),
            );
        }
        Ok(TimeSeries::new(
            vec!["volume".into(), "tone_baseline".into()],
            bucket,
            points,
        ))
    }

    pub fn aggregate_geo(&self, run_id: &str) -> Result<Vec<GeoCell>, DataError> {
        let mut stmt = self.con.prepare(
            "SELECT source_country, count(*) AS volume, avg(gdelt_tone) AS tone_baseline
             FROM (SELECT DISTINCT id, source_country, gdelt_tone FROM articles WHERE run_id = ?)
             WHERE source_country IS NOT NULL AND source_country <> ''
             GROUP BY 1 ORDER BY volume DESC",
        )?;
        let mut rows = stmt.query(params![run_id])?;
        let mut cells = Vec::new();
        while let Some(row) = rows.next()? {
            let cc: String = row.get(0)?;
            let volume: i64 = row.get(1)?;
            let tone_baseline: Option<f64> = row.get(2)?;
            let mut cell = GeoCell::new(cc, volume);
            cell.tone_baseline = tone_baseline;
            cells.push(cell);
        }
        Ok(cells)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn art(id: &str, day: u32, country: &str, tone: f64) -> Article {
        let mut a = Article::new(id, format!("https://x/{id}"), "t");
        a.domain_source = Some("d".into());
        a.source_country = Some(country.into());
        a.gdelt_tone = Some(tone);
        a.seendate = Some(Utc.with_ymd_and_hms(2026, 6, day, 12, 0, 0).unwrap());
        a
    }

    #[test]
    fn cache_roundtrip_and_miss() {
        let s = Store::memory().unwrap();
        let key = Store::cache_key(
            "doc",
            &[
                ("query".into(), "x".into()),
                ("mode".into(), "ArtList".into()),
            ],
        );
        assert!(s.get_json(&key).unwrap().is_none());
        s.put_json(&key, &serde_json::json!({"hello": "world"}), 0)
            .unwrap();
        assert_eq!(
            s.get_json(&key).unwrap().unwrap(),
            serde_json::json!({"hello": "world"})
        );
    }

    #[test]
    fn cache_key_is_order_independent() {
        let k1 = Store::cache_key("doc", &[("a".into(), "1".into()), ("b".into(), "2".into())]);
        let k2 = Store::cache_key("doc", &[("b".into(), "2".into()), ("a".into(), "1".into())]);
        assert_eq!(k1, k2);
    }

    #[test]
    fn cache_ttl_expiry() {
        let s = Store::memory().unwrap();
        s.put_cache_raw("stale", "{\"x\":1}", now_epoch() - 1000.0, 900)
            .unwrap();
        assert!(s.get_json("stale").unwrap().is_none()); // age 1000s > ttl 900s
        s.put_cache_raw("stale", "{\"x\":1}", now_epoch() - 1000.0, 0)
            .unwrap();
        assert_eq!(
            s.get_json("stale").unwrap().unwrap(),
            serde_json::json!({"x": 1})
        ); // ttl<=0 never expires
    }

    #[test]
    fn upsert_and_aggregate_timeseries_and_geo() {
        let s = Store::memory().unwrap();
        let arts = vec![
            art("1", 1, "Mali", -2.0),
            art("2", 1, "Mali", -4.0),
            art("3", 2, "France", 1.0),
            art("4", 2, "Mali", -3.0),
        ];
        assert_eq!(s.upsert_articles("run1", &arts).unwrap(), 4);
        s.upsert_articles("run1", &arts).unwrap(); // idempotent

        let ts = s.aggregate_timeseries("run1", "1d").unwrap();
        assert_eq!(
            ts.points.iter().map(|p| p.volume).collect::<Vec<_>>(),
            vec![2, 2]
        );
        assert!((ts.points[0].tone_baseline.unwrap() - (-3.0)).abs() < 1e-9); // avg(-2,-4)

        let geo = s.aggregate_geo("run1").unwrap();
        assert_eq!(geo[0].country_code, "Mali");
        assert_eq!(geo[0].volume, 3);
        assert_eq!(
            geo.iter()
                .map(|g| g.country_code.clone())
                .collect::<std::collections::HashSet<_>>(),
            ["Mali".to_string(), "France".to_string()]
                .into_iter()
                .collect()
        );
    }
}
