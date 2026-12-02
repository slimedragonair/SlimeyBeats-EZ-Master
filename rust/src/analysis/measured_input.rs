//! Measurements may drive mastering only while bound to the audio and profile that produced them.
use super::{Analysis, analyze};
use crate::audio::Audio;
use anyhow::Result;
use serde_json::Value;
use std::sync::Arc;

pub struct MeasuredInput {
    audio: Arc<Audio>,
    profile: Value,
    analysis: Analysis,
}

impl MeasuredInput {
    pub fn measure(audio: Arc<Audio>, profile: &Value) -> Result<Self> {
        let analysis = analyze(&audio, profile)?;
        Ok(Self {
            audio,
            profile: profile.clone(),
            analysis,
        })
    }

    pub fn audio(&self) -> &Arc<Audio> {
        &self.audio
    }

    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    pub fn matches(&self, audio: &Audio, profile: &Value) -> bool {
        self.profile == *profile && self.audio.same_pcm(audio)
    }

    pub(crate) fn profile(&self) -> &Value {
        &self.profile
    }
}
