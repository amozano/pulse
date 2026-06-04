//! Merge separate tone + volume timelines into one anomaly-annotated series.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use pulse_core::{TimeSeries, TonePoint};

use crate::timeseries::detect_anomalies;

/// Merge a tone timeline and a volume timeline by timestamp, then detect anomalies.
/// Returns None when neither timeline has data.
pub fn merge_timelines(
    tone: Option<&TimeSeries>,
    volume: Option<&TimeSeries>,
) -> Option<TimeSeries> {
    if tone.is_none() && volume.is_none() {
        return None;
    }
    // (volume, tone_baseline) keyed by bucket timestamp; BTreeMap keeps it time-sorted.
    let mut by_t: BTreeMap<DateTime<Utc>, (i64, Option<f64>)> = BTreeMap::new();
    if let Some(t) = tone {
        for p in &t.points {
            by_t.entry(p.t).or_insert((0, None)).1 = p.tone_baseline;
        }
    }
    if let Some(v) = volume {
        for p in &v.points {
            by_t.entry(p.t).or_insert((0, None)).0 = p.volume;
        }
    }
    let points: Vec<TonePoint> = by_t
        .into_iter()
        .map(|(t, (vol, tb))| TonePoint::new(t, vol).with_baseline(tb))
        .collect();
    let merged = TimeSeries::new(vec!["volume".into(), "tone_baseline".into()], "1d", points);
    Some(detect_anomalies(&merged, 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone, Utc};

    #[test]
    fn merges_by_timestamp_and_sorts() {
        let t0 = Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap();
        let tone = TimeSeries::new(
            vec!["tone_baseline".into()],
            "1d",
            vec![
                TonePoint::new(t0 + Duration::days(1), 0).with_baseline(Some(-2.0)),
                TonePoint::new(t0, 0).with_baseline(Some(-1.0)),
            ],
        );
        let vol = TimeSeries::new(
            vec!["volume".into()],
            "1d",
            vec![
                TonePoint::new(t0, 120),
                TonePoint::new(t0 + Duration::days(1), 185),
            ],
        );
        let merged = merge_timelines(Some(&tone), Some(&vol)).unwrap();
        assert_eq!(merged.points.len(), 2);
        assert_eq!(merged.points[0].t, t0); // sorted
        assert_eq!(merged.points[0].volume, 120);
        assert_eq!(merged.points[0].tone_baseline, Some(-1.0));
        assert_eq!(merged.points[1].volume, 185);
        assert!(merge_timelines(None, None).is_none());
    }
}
