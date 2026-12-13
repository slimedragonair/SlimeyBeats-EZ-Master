use super::{JobKind, MasterCraftApp, State};
use crate::{
    export,
    gui::{crystal_button, mastering_controls::format_label, theme},
};
use eframe::egui::{self, RichText};
use std::path::Path;

impl MasterCraftApp {
    pub(in crate::gui) fn show_review_queue(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
    ) -> bool {
        if self.tracks.is_empty()
            || (self.tracks.len() == 1 && self.export_queue.reviews.is_empty())
        {
            self.export_queue.open = false;
            return false;
        }
        let open = self.export_queue.open;
        let label = if open {
            "Back to settings"
        } else {
            "Review queue"
        };
        if ui
            .add(
                crystal_button::secondary(label)
                    .selected(open)
                    .min_size(egui::vec2(ui.available_width(), 32.)),
            )
            .on_hover_text(
                "Audition previews, check the versions you want and export them together.",
            )
            .clicked()
        {
            self.export_queue.open = !open;
        }
        if !self.export_queue.open {
            return false;
        }
        self.refresh_reviews();
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        ui.small("Listen with B, then check each version. Edits clear its approval. Existing names get a number.");
        ui.add(egui::Label::new(self.settings.out_dir.display().to_string()).truncate())
            .on_hover_text(self.settings.out_dir.display().to_string());

        let checked = self
            .export_queue
            .reviews
            .values()
            .filter(|review| review.checked);
        let count = checked.clone().count();
        let retry = count != 0
            && checked
                .clone()
                .all(|r| !matches!(r.outcome.state, State::Pending));
        let action = if retry {
            "Retry missing deliveries"
        } else {
            "Export reviewed tracks"
        };
        let export = crystal_button::primary(action)
            .min_size(egui::vec2(ui.available_width(), 36.))
            .wrap();
        if ui
            .add_enabled(
                !self.busy && count > 0 && self.eq_live.pending.is_none(),
                export,
            )
            .on_hover_text("Save checked versions and keep files already completed.")
            .clicked()
        {
            self.export_reviewed(ctx);
        }
        if self.eq_live.pending.is_some() {
            ui.small("Waiting for EQ measurements…");
        } else if self.active_job == Some(JobKind::ReviewedExport) {
            ui.small("Exporting in order · Cancel in the status bar");
        } else if retry {
            ui.small(self.export_queue.summary(self.tracks.len()));
        } else {
            ui.small(format!(
                "{count} of {} checked · unchecked tracks are skipped",
                self.tracks.len()
            ));
        }
        egui::ScrollArea::vertical()
            .id_salt("reviewed-exports")
            .max_height((ui.available_height() - 10.).max(0.))
            .show(ui, |ui| {
                for index in 0..self.tracks.len() {
                    ui.push_id(index, |ui| self.review_row(ui, index));
                }
            });
        true
    }

    fn review_row(&mut self, ui: &mut egui::Ui, index: usize) {
        ui.separator();
        let path = &self.tracks[index].path;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let info = self.reviewable(index);
        let mut checked = self
            .export_queue
            .reviews
            .get(path)
            .is_some_and(|r| r.checked);
        let changed = ui
            .add_enabled(
                !self.busy && info.is_ok(),
                egui::Checkbox::new(&mut checked, format!("{:02}  {name}", index + 1)),
            )
            .on_hover_text(path.display().to_string())
            .changed();
        if changed {
            if checked {
                if let Err(error) = self.approve(index) {
                    self.error = Some(format!("Review: {error:#}"));
                }
            } else if let Some(review) = self.export_queue.reviews.get_mut(path) {
                review.checked = false;
            }
        }

        let track = &self.tracks[index];
        let review = self.export_queue.reviews.get(&track.path);
        if let Err(reason) = info {
            ui.colored_label(theme::BONE, format!("Skipped · {reason}"));
        } else if !checked {
            ui.small(if review.is_some() {
                "Skipped · check again to approve"
            } else {
                "Unchecked · skipped"
            });
        } else if let Some(review) = review {
            match &review.outcome.state {
                State::Completed => {
                    ui.colored_label(theme::SLIME, "Completed");
                }
                State::Failed(error) => {
                    ui.colored_label(theme::BONE, format!("Failed · {error}"));
                }
                State::Skipped => {
                    ui.colored_label(theme::BONE, "Skipped · cancelled");
                }
                State::Pending => {}
            }
        }
        let Some(report) = track.result.as_ref().and_then(|r| r.report.as_ref()) else {
            return;
        };
        let rate = if self.settings.output_sr == 0 {
            report.output.sample_rate
        } else {
            self.settings.output_sr
        };
        let metrics = &report.output.metrics;
        ui.label(
            RichText::new(format!(
                "{rate} Hz · preview {:.1} LUFS · {:.1} dBTP",
                metrics.integrated_lufs, metrics.true_peak_dbtp
            ))
            .size(13.),
        );
        for format in &self.settings.formats {
            let saved = review
                .filter(|r| r.checked)
                .and_then(|r| {
                    r.outcome
                        .exports
                        .iter()
                        .find(|item| item["format"] == format.as_str())
                })
                .and_then(|item| item["path"].as_str());
            let label = format_label(format);
            if let Some(path) = saved {
                let name = Path::new(path)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                ui.colored_label(theme::SLIME, format!("Saved {label} · {name}"))
                    .on_hover_text(path);
            } else {
                let (stem, ext) = export::output_name(&track.path, &self.settings.suffix, format);
                ui.label(format!("{label} · {stem}.{ext}"));
            }
        }
        for issue in report
            .output
            .issues
            .iter()
            .filter(|flag| flag.severity > 0.)
        {
            ui.colored_label(
                theme::BONE,
                format!("Listen for {}", issue.key.replace('_', " ")),
            )
            .on_hover_text(&issue.detail);
        }
        for note in &report.notes {
            if !note.starts_with("Native Rust processing")
                && !note.starts_with("Preview is in memory")
                && (!note.starts_with("Manual EQ:") || note.contains("limited by"))
            {
                ui.label(RichText::new(note).size(13.).color(theme::BONE));
            }
        }
    }
}
