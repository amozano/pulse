//! Deterministic instability-risk forecasting.
//!
//! The classic Culturomics-2.0 signal: a sustained decline in media tone (optionally with a
//! coverage-volume surge) precedes instability. We compute a transparent risk score with EXPLICIT
//! uncertainty and caveats — never a bare prediction.

use pulse_core::{Anomaly, Forecast, TimeSeries, TonePoint};

use crate::tone::normalize_baseline;

fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Normalized tone series ([-1,1]), preferring the dictionary baseline, else cognitive.
fn tone_values(points: &[TonePoint]) -> Vec<f64> {
    let baseline: Vec<f64> = points
        .iter()
        .filter_map(|p| normalize_baseline(p.tone_baseline))
        .collect();
    if !baseline.is_empty() {
        return baseline;
    }
    points
        .iter()
        .filter_map(|p| p.tone_cognitive.map(|c| c / 10.0))
        .collect()
}

fn thirds_mean(values: &[f64]) -> (f64, f64) {
    let n = values.len();
    let k = (n / 3).max(1);
    let early = values[..k].iter().sum::<f64>() / k as f64;
    let late = values[n - k..].iter().sum::<f64>() / k as f64;
    (early, late)
}

/// Score instability risk from a tone (and volume) trajectory. Deterministic + uncertainty.
pub fn instability_risk(ts: &TimeSeries, horizon: &str) -> Forecast {
    let tone = tone_values(&ts.points);
    if tone.len() < 4 {
        return Forecast {
            horizon: horizon.to_string(),
            instability_risk: 0.0,
            direction: "uncertain".to_string(),
            drivers: vec!["insufficient time-series data to assess a trajectory".to_string()],
            confidence: 0.1,
            method: "tone-trajectory (deterministic) — insufficient data".to_string(),
            caveats: vec![
                "fewer than 4 tone observations".to_string(),
                "media-tone proxy, not ground truth".to_string(),
            ],
            scenarios: vec![],
        };
    }

    let (early, late) = thirds_mean(&tone);
    let slope = late - early;
    let level = late;

    let negativity = clamp01(1.0 - (level + 1.0) / 2.0);
    let decline = clamp01(-slope * 1.5);
    let volumes: Vec<f64> = ts
        .points
        .iter()
        .filter(|p| p.volume != 0)
        .map(|p| p.volume as f64)
        .collect();
    let mut volume_surge = 0.0;
    if volumes.len() >= 4 {
        let (ev, lv) = thirds_mean(&volumes);
        volume_surge = clamp01((lv - ev) / ev.max(1.0));
    }

    let mut risk = clamp01(0.50 * negativity + 0.35 * decline + 0.15 * volume_surge);

    let recent_drops: Vec<&Anomaly> = ts
        .anomalies
        .iter()
        .filter(|a| (a.kind == "drop" || a.kind == "changepoint") && a.metric.contains("tone"))
        .collect();
    if !recent_drops.is_empty() {
        risk = clamp01(risk + 0.05 * recent_drops.len() as f64);
    }

    let eps = 0.05;
    let direction = if slope < -eps {
        "escalating"
    } else if slope > eps {
        "de-escalating"
    } else {
        "stable"
    };

    let mut drivers = vec![format!(
        "tone {} from {:+.2} to {:+.2} (normalized)",
        if slope < 0.0 { "declined" } else { "rose" },
        early,
        late
    )];
    if level < -0.2 {
        drivers.push(format!("coverage tone is net-negative (level {level:+.2})"));
    }
    if volume_surge > 0.2 {
        drivers.push(format!(
            "coverage volume surged (+{:.0}% late vs early)",
            volume_surge * 100.0
        ));
    }
    for a in &recent_drops {
        drivers.push(format!(
            "{} anomaly in {} (z={:+.1})",
            a.kind, a.metric, a.zscore
        ));
    }

    let confidence = (0.3 + 0.06 * tone.len() as f64).clamp(0.1, 0.8);

    Forecast {
        horizon: horizon.to_string(),
        instability_risk: round3(risk),
        direction: direction.to_string(),
        drivers,
        confidence: round3(confidence),
        method: "tone-trajectory level+slope + volume surge + anomaly bump (deterministic)"
            .to_string(),
        caveats: vec![
            "media-tone is a proxy for sentiment, not ground-truth instability".to_string(),
            "short windows are noisy; treat as a risk signal, not a prediction".to_string(),
            "GDELT source/language coverage is uneven across regions".to_string(),
        ],
        scenarios: scenarios(direction, risk),
    }
}

fn scenarios(direction: &str, risk: f64) -> Vec<String> {
    if direction == "escalating" && risk >= 0.5 {
        vec![
            "Base case: continued tone decline; elevated unrest/escalation risk over the horizon."
                .to_string(),
            "Alt: a de-escalatory event (talks, aid) reverses tone and lowers risk.".to_string(),
        ]
    } else if direction == "de-escalating" {
        vec!["Base case: tone recovery continues; risk subsides barring a shock.".to_string()]
    } else {
        vec![
            "Base case: conditions hold near current levels; watch for a sustained tone break."
                .to_string(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn ts(values: &[f64]) -> TimeSeries {
        let t0 = Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap();
        let points = values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                TonePoint::new(t0 + chrono::Duration::days(i as i64), 0).with_baseline(Some(v))
            })
            .collect();
        TimeSeries::new(vec!["tone_baseline".into()], "1d", points)
    }

    #[test]
    fn insufficient_data_is_low_confidence_uncertain() {
        let fc = instability_risk(&ts(&[0.1, -0.2]), "14d");
        assert_eq!(fc.direction, "uncertain");
        assert!(fc.confidence <= 0.2);
        assert_eq!(fc.instability_risk, 0.0);
    }

    #[test]
    fn declining_negative_tone_is_escalating_high_risk() {
        let fc = instability_risk(&ts(&[-1.0, -2.0, -3.0, -5.0, -7.0, -8.0, -9.0]), "14d");
        assert_eq!(fc.direction, "escalating");
        assert!(fc.instability_risk > 0.5);
        assert!(fc.confidence > 0.0 && fc.confidence < 1.0);
        assert!(!fc.caveats.is_empty() && !fc.scenarios.is_empty());
        assert!(fc.drivers.iter().any(|d| d.contains("declined")));
    }

    #[test]
    fn improving_tone_is_de_escalating_lower_risk() {
        let fc = instability_risk(&ts(&[-8.0, -6.0, -4.0, -2.0, 0.0, 2.0, 4.0]), "14d");
        assert_eq!(fc.direction, "de-escalating");
        assert!(fc.instability_risk < 0.5);
    }
}
