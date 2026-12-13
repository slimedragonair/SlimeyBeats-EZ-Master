//! Manual EQ and polarity belong to a queue item; other mastering choices are shared.
use super::{app::MasterCraftApp, plots::Waveform};
use crate::config::{EqBand, Settings, default_eq};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TrackEq {
    bands: Vec<EqBand>,
    output_db: f64,
    hold: bool,
    #[serde(default)]
    invert_right: bool,
}

impl Default for TrackEq {
    fn default() -> Self {
        Self {
            bands: default_eq(),
            output_db: 0.,
            hold: Settings::default().eq_hold_loudness,
            invert_right: false,
        }
    }
}

impl TrackEq {
    pub(super) fn capture(settings: &Settings) -> Self {
        Self {
            bands: settings.manual_eq.clone(),
            output_db: settings.eq_output_db,
            hold: settings.eq_hold_loudness,
            invert_right: settings.invert_right(),
        }
    }

    pub(super) fn apply(&self, settings: &mut Settings) {
        settings.set_invert_right(self.invert_right);
        self.apply_eq(settings);
    }

    pub(super) fn apply_eq(&self, settings: &mut Settings) {
        settings.manual_eq.clone_from(&self.bands);
        settings.eq_output_db = self.output_db;
        settings.eq_hold_loudness = self.hold;
    }

    pub(super) fn validate(&self) -> anyhow::Result<()> {
        let mut settings = Settings::default();
        self.apply(&mut settings);
        settings.validate()
    }

    pub(super) fn from_report(configuration: &serde_json::Value) -> Option<Self> {
        let eq = Self {
            bands: serde_json::from_value(configuration.get("manual_eq")?.clone()).ok()?,
            output_db: configuration.get("eq_output_db")?.as_f64()?,
            hold: configuration.get("eq_hold_loudness")?.as_bool()?,
            invert_right: configuration["modules"]["polarity"]["invert_right"].as_bool()
                == Some(true),
        };
        eq.validate().ok().map(|()| eq)
    }
}

impl MasterCraftApp {
    pub(super) fn track_eq(&self, index: usize) -> TrackEq {
        if self.selected == Some(index) {
            TrackEq::capture(&self.settings)
        } else {
            self.tracks[index].eq.clone()
        }
    }

    pub(super) fn select_track(&mut self, index: Option<usize>) {
        if self.busy || self.selected == index {
            return;
        }
        if let Some(previous) = self.selected.and_then(|i| self.tracks.get_mut(i)) {
            previous.eq = TrackEq::capture(&self.settings);
        }
        self.load_track_selection(index);
    }

    pub(super) fn load_track_selection(&mut self, index: Option<usize>) {
        self.selected = index.filter(|&i| i < self.tracks.len());
        self.selected
            .map(|i| self.tracks[i].eq.clone())
            .unwrap_or_default()
            .apply(&mut self.settings);
        self.reset_track_monitor();
    }

    fn reset_track_monitor(&mut self) {
        self.loaded = None;
        self.player.unload();
        self.waveform = Waveform::default();
        self.eq_waveform = Waveform::default();
        self.playback_spectrum.reset();
        self.eq_live.reset_source();
        self.eq_dirty = false;
        self.suggested_eq = None;
        self.suggestion_note = None;
    }
}

#[cfg(test)]
#[path = "track_eq_tests.rs"]
mod tests;
