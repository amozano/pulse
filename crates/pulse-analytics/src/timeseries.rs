//! Time-series smoothing, anomalies, change-points.

use pulse_core::{Anomaly, TimeSeries, TonePoint};

const METRICS: [&str; 3] = ["volume", "tone_baseline", "tone_cognitive"];

/// Trailing moving average (the classic culturomics smoother). `window <= 1` → unchanged copy.
pub fn rolling_mean(values: &[f64], window: usize) -> Vec<f64> {
    if window <= 1 {
        return values.to_vec();
    }
    let mut out = Vec::with_capacity(values.len());
    for i in 0..values.len() {
        let lo = (i + 1).saturating_sub(window);
        let chunk = &values[lo..=i];
        out.push(chunk.iter().sum::<f64>() / chunk.len() as f64);
    }
    out
}

fn mean_std(values: &[f64]) -> (f64, f64) {
    let n = values.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    let m = values.iter().sum::<f64>() / n as f64;
    let var = values.iter().map(|v| (v - m).powi(2)).sum::<f64>() / n as f64;
    (m, var.sqrt())
}

fn metric_value(p: &TonePoint, metric: &str) -> Option<f64> {
    match metric {
        "volume" => Some(p.volume as f64),
        "tone_baseline" => p.tone_baseline,
        "tone_cognitive" => p.tone_cognitive,
        _ => None,
    }
}

/// (index, value) pairs for a metric, skipping points where it is None.
fn series(points: &[TonePoint], metric: &str) -> Vec<(usize, f64)> {
    points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| metric_value(p, metric).map(|v| (i, v)))
        .collect()
}

/// Flag points whose metric deviates `>= threshold` sigma from the series mean.
/// z>0 → 'spike'; z<0 → 'drop'.
pub fn zscore_anomalies(points: &[TonePoint], metric: &str, threshold: f64) -> Vec<Anomaly> {
    let s = series(points, metric);
    if s.len() < 3 {
        return vec![];
    }
    let (mean, std) = mean_std(&s.iter().map(|&(_, v)| v).collect::<Vec<_>>());
    if std == 0.0 {
        return vec![];
    }
    let mut out = vec![];
    for &(idx, v) in &s {
        let z = (v - mean) / std;
        if z.abs() >= threshold {
            out.push(Anomaly {
                t: points[idx].t,
                kind: if z > 0.0 { "spike" } else { "drop" }.to_string(),
                metric: metric.to_string(),
                zscore: z,
                note: None,
            });
        }
    }
    out
}

/// Two-sided CUSUM change-point detection on a standardized metric.
pub fn cusum_changepoints(
    points: &[TonePoint],
    metric: &str,
    threshold: f64,
    drift: f64,
) -> Vec<Anomaly> {
    let s = series(points, metric);
    if s.len() < 4 {
        return vec![];
    }
    let (mean, std) = mean_std(&s.iter().map(|&(_, v)| v).collect::<Vec<_>>());
    if std == 0.0 {
        return vec![];
    }
    let (mut gp, mut gn) = (0.0_f64, 0.0_f64);
    let mut out = vec![];
    for &(idx, v) in &s {
        let z = (v - mean) / std;
        gp = (gp + z - drift).max(0.0);
        gn = (gn + z + drift).min(0.0);
        if gp > threshold || gn < -threshold {
            out.push(Anomaly {
                t: points[idx].t,
                kind: "changepoint".to_string(),
                metric: metric.to_string(),
                zscore: if gp > threshold { gp } else { gn },
                note: None,
            });
            gp = 0.0;
            gn = 0.0;
        }
    }
    out
}

/// Return a copy of `ts` with anomalies across all present metrics (z-score + CUSUM).
pub fn detect_anomalies(ts: &TimeSeries, zthreshold: f64) -> TimeSeries {
    let mut found = vec![];
    for metric in METRICS {
        if ts.points.iter().any(|p| metric_value(p, metric).is_some()) {
            found.extend(zscore_anomalies(&ts.points, metric, zthreshold));
            found.extend(cusum_changepoints(&ts.points, metric, 4.0, 0.5));
        }
    }
    found.sort_by(|a, b| a.t.cmp(&b.t).then_with(|| a.metric.cmp(&b.metric)));
    let mut out = ts.clone();
    out.anomalies = found;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn ts(values: &[f64], volumes: Option<&[i64]>) -> TimeSeries {
        let t0 = Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap();
        let points = values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let mut p = TonePoint::new(t0 + chrono::Duration::days(i as i64), 0);
                p.tone_baseline = Some(v);
                if let Some(vols) = volumes {
                    p.volume = vols[i];
                }
                p
            })
            .collect();
        TimeSeries::new(vec!["tone_baseline".into()], "1d", points)
    }

    #[test]
    fn rolling_mean_smooths() {
        assert_eq!(
            rolling_mean(&[1.0, 2.0, 3.0, 4.0], 1),
            vec![1.0, 2.0, 3.0, 4.0]
        );
        let out = rolling_mean(&[0.0, 0.0, 6.0, 0.0], 3);
        assert!((out[2] - 2.0).abs() < 1e-9); // mean(0,0,6)
    }

    #[test]
    fn zscore_flags_drop() {
        let series = ts(&[0.0, 0.0, 0.0, 0.0, 0.0, -10.0, 0.0, 0.0], None);
        let anoms = zscore_anomalies(&series.points, "tone_baseline", 2.0);
        assert_eq!(anoms.len(), 1);
        assert_eq!(anoms[0].kind, "drop");
        assert_eq!(anoms[0].metric, "tone_baseline");
        assert!(anoms[0].zscore < 0.0);
    }

    #[test]
    fn zscore_needs_variance_and_points() {
        assert!(zscore_anomalies(
            &ts(&[1.0, 1.0, 1.0, 1.0], None).points,
            "tone_baseline",
            2.0
        )
        .is_empty());
        assert!(zscore_anomalies(&ts(&[1.0, 2.0], None).points, "tone_baseline", 2.0).is_empty());
    }

    #[test]
    fn detect_returns_copy_with_anomalies() {
        let series = ts(
            &[0.0, 0.0, 0.0, 0.0, 0.0, -10.0, 0.0, 0.0],
            Some(&[1, 1, 1, 1, 1, 1, 1, 1]),
        );
        let out = detect_anomalies(&series, 2.0);
        assert!(out.anomalies.iter().any(|a| a.kind == "drop"));
    }
}
