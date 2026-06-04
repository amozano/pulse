//! Deterministic, LLM-free analytics — the reproducible core of PULSE.
//!
//! Every function is pure and tested. The Culturomics-2.0 moves
//! (smooth the tone trajectory, flag sustained deflections, score instability risk with explicit
//! uncertainty) live here; the LLM agents only *narrate* these results.

pub mod forecast;
pub mod merge;
pub mod timeseries;
pub mod tone;

pub use forecast::instability_risk;
pub use merge::merge_timelines;
pub use timeseries::{cusum_changepoints, detect_anomalies, rolling_mean, zscore_anomalies};
pub use tone::{aggregate_emotion, mean_baseline, normalize_baseline, pearson, tone_divergence};
