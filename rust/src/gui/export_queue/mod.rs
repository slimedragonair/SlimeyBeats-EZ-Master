//! Session-only approvals: bind a source path to its measured PCM and effective settings.
mod delivery;
#[cfg(test)]
mod tests;
mod view;

use super::{
    app::{JobKind, MasterCraftApp},
    eq_jobs, mastering_preview_state,
};
use crate::{audio::Audio, config::Settings};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Weak, atomic::Ordering},
};

#[derive(Default)]
pub(super) struct ExportQueue {
    pub(super) open: bool,
    reviews: HashMap<PathBuf, Review>,
}

struct Review {
    // Keep an identity, never an old preview's sample buffer.
    audio: Weak<Audio>,
    settings: Vec<u8>,
    checked: bool,
    outcome: Outcome,
}

#[derive(Clone, Default)]
pub(super) struct Outcome {
    state: State,
    exports: Vec<serde_json::Value>,
    report: Option<PathBuf>,
}

#[derive(Clone, Default)]
enum State {
    #[default]
    Pending,
    Completed,
    Failed(String),
    Skipped,
}

impl ExportQueue {
    pub(super) fn summary(&self, total: usize) -> String {
        let mut completed = 0;
        let mut failed = 0;
        for review in self.reviews.values().filter(|row| row.checked) {
            match review.outcome.state {
                State::Completed => completed += 1,
                State::Failed(_) => failed += 1,
                _ => {}
            }
        }
        let skipped = total.saturating_sub(completed + failed);
        format!("Reviewed export · {completed} completed · {failed} failed · {skipped} skipped")
    }
}

impl MasterCraftApp {
    fn delivery_settings(&self, index: usize) -> Settings {
        let mut settings = self.settings.clone();
        self.track_eq(index).apply(&mut settings);
        settings
    }

    fn reviewable(&self, index: usize) -> Result<Settings> {
        let settings = self.delivery_settings(index);
        let result = self.tracks[index]
            .result
            .as_ref()
            .context("Master this track first")?;
        let report = result.report.as_ref().context("Master this track first")?;
        ensure!(
            result.after.is_some(),
            "Missing preview · master this track"
        );
        ensure!(
            !mastering_preview_state::direction_changed(report, &settings),
            "Direction changed · re-master before review"
        );
        ensure!(
            eq_jobs::settings_match(result, &settings),
            "EQ or ceiling changed · select this track and wait for measurements"
        );
        settings.validate()?;
        ensure!(
            !settings.out_dir.as_os_str().is_empty(),
            "Choose an output folder"
        );
        Ok(settings)
    }

    fn approve(&mut self, index: usize) -> Result<()> {
        let settings = serde_json::to_vec(&self.reviewable(index)?)?;
        let track = &self.tracks[index];
        let audio = track
            .result
            .as_ref()
            .and_then(|r| r.after.as_ref())
            .context("Missing preview")?;
        if let Some(review) = self.export_queue.reviews.get_mut(&track.path)
            && review.audio.ptr_eq(&Arc::downgrade(audio))
            && review.settings == settings
        {
            review.checked = true;
        } else {
            self.export_queue.reviews.insert(
                track.path.clone(),
                Review {
                    audio: Arc::downgrade(audio),
                    settings,
                    checked: true,
                    outcome: Outcome::default(),
                },
            );
        }
        Ok(())
    }

    // Run even with the checklist closed: undoing an edit must not re-check a version.
    pub(super) fn refresh_reviews(&mut self) {
        if self.export_queue.reviews.is_empty() || self.active_job == Some(JobKind::ReviewedExport)
        {
            return;
        }
        self.export_queue
            .reviews
            .retain(|_, review| review.audio.strong_count() != 0);
        for (index, track) in self.tracks.iter().enumerate() {
            let Some(review) = self.export_queue.reviews.get(&track.path) else {
                continue;
            };
            if !track
                .result
                .as_ref()
                .and_then(|r| r.after.as_ref())
                .is_some_and(|audio| review.audio.ptr_eq(&Arc::downgrade(audio)))
            {
                self.export_queue.reviews.remove(&track.path);
            } else if review.checked
                && !serde_json::to_vec(&self.delivery_settings(index))
                    .is_ok_and(|settings| settings == review.settings)
            {
                self.export_queue
                    .reviews
                    .get_mut(&track.path)
                    .unwrap()
                    .checked = false;
            }
        }
    }

    fn reviewed_jobs(&mut self) -> Vec<delivery::Job> {
        self.refresh_reviews();
        let mut jobs = Vec::new();
        for (index, track) in self.tracks.iter().enumerate() {
            let Some(review) = self
                .export_queue
                .reviews
                .get(&track.path)
                .filter(|r| r.checked)
            else {
                continue;
            };
            if let Ok(settings) = self.reviewable(index) {
                jobs.push(delivery::Job {
                    index,
                    file: track.path.clone(),
                    result: track.result.clone().unwrap(),
                    settings,
                    outcome: review.outcome.clone(),
                });
            } else {
                self.export_queue
                    .reviews
                    .get_mut(&track.path)
                    .unwrap()
                    .checked = false;
            }
        }
        jobs
    }

    fn export_reviewed(&mut self, ctx: &egui::Context) {
        if self.busy || self.eq_live.pending.is_some() {
            return;
        }
        let jobs = self.reviewed_jobs();
        if jobs.is_empty() {
            self.status = "No current reviews · check the previews again".into();
            return;
        }
        self.busy = true;
        self.active_job = Some(JobKind::ReviewedExport);
        self.error = None;
        self.progress = 0.;
        self.status = "Exporting reviewed tracks".into();
        self.cancel.store(false, Ordering::Relaxed);
        delivery::start(jobs, self.tx.clone(), self.cancel.clone(), ctx.clone());
    }

    pub(super) fn record_delivery(&mut self, index: usize, outcome: Outcome) {
        let Some(track) = self.tracks.get_mut(index) else {
            return;
        };
        let Some(review) = self.export_queue.reviews.get_mut(&track.path) else {
            return;
        };
        track.status = match &outcome.state {
            State::Completed => "Exported",
            State::Failed(error) => {
                self.error = Some(format!(
                    "Export track {}: {error}. See Review queue for details.",
                    index + 1
                ));
                "Export failed · see review"
            }
            State::Skipped => "Skipped · cancelled",
            State::Pending => return,
        }
        .into();
        if !outcome.exports.is_empty()
            && let Some(result) = track.result.as_mut()
            && result
                .after
                .as_ref()
                .is_some_and(|a| review.audio.ptr_eq(&Arc::downgrade(a)))
            && let Some(report) = &mut Arc::make_mut(result).report
        {
            report.exports.clone_from(&outcome.exports);
        }
        review.outcome = outcome;
    }
}
