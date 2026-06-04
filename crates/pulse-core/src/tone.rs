//! Emotion model (the deterministic-friendly subset of `pulse/models/tone.py`).

use serde::{Deserialize, Serialize};

/// Multi-dimensional emotional read: valence/intensity + six base emotions, each component-wise
/// averageable. The LLM cognitive read (stance/frame/sarcasm) lands with the rig agent phase.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct EmotionVector {
    #[serde(default)]
    pub valence: f64,
    #[serde(default)]
    pub intensity: f64,
    #[serde(default)]
    pub anger: f64,
    #[serde(default)]
    pub fear: f64,
    #[serde(default)]
    pub sadness: f64,
    #[serde(default)]
    pub joy: f64,
    #[serde(default)]
    pub hope: f64,
    #[serde(default)]
    pub trust: f64,
}
