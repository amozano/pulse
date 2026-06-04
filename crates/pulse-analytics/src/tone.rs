//! Deterministic tone analytics — the reproducible dictionary baseline. The cognitive (LLM)
//! read + divergence merge arrives with the agent layer; here we keep only the math that needs
//! no model.

use pulse_core::{Article, EmotionVector};

const TONE_SCALE: f64 = 10.0;
const EMOTION_FIELDS: usize = 8;

/// Map a GDELT AvgTone (~[-10,10]) to [-1,1] to compare with an LLM valence.
pub fn normalize_baseline(tone: Option<f64>) -> Option<f64> {
    tone.map(|t| (t / TONE_SCALE).clamp(-1.0, 1.0))
}

/// Mean normalized GDELT tone over articles that carry a baseline. None if none do.
pub fn mean_baseline(articles: &[Article]) -> Option<f64> {
    let vals: Vec<f64> = articles
        .iter()
        .filter_map(|a| normalize_baseline(a.gdelt_tone))
        .collect();
    if vals.is_empty() {
        None
    } else {
        Some(vals.iter().sum::<f64>() / vals.len() as f64)
    }
}

/// |baseline - cognitive valence| in [0,2]. None if there is no baseline to compare against.
pub fn tone_divergence(baseline_norm: Option<f64>, valence: f64) -> Option<f64> {
    baseline_norm.map(|b| (b - valence).abs())
}

/// Pearson correlation. None if < 2 points, length mismatch, or zero variance in either series.
pub fn pearson(xs: &[f64], ys: &[f64]) -> Option<f64> {
    let n = xs.len();
    if n < 2 || n != ys.len() {
        return None;
    }
    let nf = n as f64;
    let mx = xs.iter().sum::<f64>() / nf;
    let my = ys.iter().sum::<f64>() / nf;
    let sxx: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
    let syy: f64 = ys.iter().map(|y| (y - my).powi(2)).sum();
    if sxx == 0.0 || syy == 0.0 {
        return None;
    }
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| (x - mx) * (y - my)).sum();
    Some((sxy / (sxx.sqrt() * syy.sqrt())).clamp(-1.0, 1.0))
}

/// Component-wise mean of emotion vectors. Empty input → neutral zero vector.
pub fn aggregate_emotion(vectors: &[EmotionVector]) -> EmotionVector {
    if vectors.is_empty() {
        return EmotionVector::default();
    }
    let n = vectors.len() as f64;
    let mean = |f: fn(&EmotionVector) -> f64| vectors.iter().map(f).sum::<f64>() / n;
    let v = EmotionVector {
        valence: mean(|e| e.valence),
        intensity: mean(|e| e.intensity),
        anger: mean(|e| e.anger),
        fear: mean(|e| e.fear),
        sadness: mean(|e| e.sadness),
        joy: mean(|e| e.joy),
        hope: mean(|e| e.hope),
        trust: mean(|e| e.trust),
    };
    debug_assert_eq!(EMOTION_FIELDS, 8);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arts(tones: &[Option<f64>]) -> Vec<Article> {
        tones
            .iter()
            .enumerate()
            .map(|(i, &t)| {
                let mut a = Article::new(format!("a{i}"), format!("https://x/{i}"), "t");
                a.gdelt_tone = t;
                a
            })
            .collect()
    }

    #[test]
    fn normalize_baseline_clamps_and_handles_none() {
        assert_eq!(normalize_baseline(Some(5.0)), Some(0.5));
        assert_eq!(normalize_baseline(Some(-25.0)), Some(-1.0));
        assert_eq!(normalize_baseline(Some(50.0)), Some(1.0));
        assert_eq!(normalize_baseline(None), None);
    }

    #[test]
    fn mean_baseline_ignores_missing_and_empty() {
        let m = mean_baseline(&arts(&[Some(2.0), Some(4.0), None])).unwrap();
        assert!((m - 0.3).abs() < 1e-9); // mean(0.2, 0.4)
        assert_eq!(mean_baseline(&arts(&[None, None])), None);
        assert_eq!(mean_baseline(&[]), None);
    }

    #[test]
    fn tone_divergence_cases() {
        assert_eq!(tone_divergence(None, 0.5), None);
        assert!((tone_divergence(Some(0.2), 0.5).unwrap() - 0.3).abs() < 1e-9);
        assert!((tone_divergence(Some(-0.5), 0.5).unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn pearson_edges_and_values() {
        assert!((pearson(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]).unwrap() - 1.0).abs() < 1e-9);
        assert!((pearson(&[1.0, 2.0, 3.0], &[6.0, 4.0, 2.0]).unwrap() + 1.0).abs() < 1e-9);
        assert_eq!(pearson(&[1.0], &[1.0]), None);
        assert_eq!(pearson(&[1.0, 1.0, 1.0], &[2.0, 3.0, 4.0]), None);
    }

    #[test]
    fn aggregate_emotion_mean_and_empty() {
        let v1 = EmotionVector {
            valence: -0.4,
            intensity: 0.6,
            fear: 0.8,
            ..Default::default()
        };
        let v2 = EmotionVector {
            valence: 0.0,
            intensity: 0.4,
            fear: 0.4,
            ..Default::default()
        };
        let agg = aggregate_emotion(&[v1, v2]);
        assert!((agg.valence + 0.2).abs() < 1e-9);
        assert!((agg.fear - 0.6).abs() < 1e-9);
        assert_eq!(aggregate_emotion(&[]).valence, 0.0);
    }
}
