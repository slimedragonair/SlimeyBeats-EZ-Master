//! A single pinned transport for the current clip recipe and its initial-import reference.
use super::state::Studio;
use crate::gui::{crystal_button, crystal_slider::CrystalSlider, theme};
use eframe::egui;
use std::sync::atomic::Ordering;

pub(super) fn dock(studio: &mut Studio, ui: &mut egui::Ui) {
    let selection = studio.arrangement.editor.selection;
    let matched = studio
        .arrangement
        .audition_match
        .is_some_and(|(epoch, range, _)| {
            epoch == studio.arrangement.editor.epoch && range == selection
        });
    if !matched {
        studio.arrangement.audition_match = None;
    }
    let rate = studio.player.rate.max(1) as f64;
    let duration = studio
        .arrangement
        .editor
        .document()
        .map_or(0, |doc| doc.duration_frames());
    if studio
        .arrangement
        .audition_loop
        .is_some_and(|range| range.end_frame > duration)
    {
        studio.arrangement.audition_loop = None;
    }
    let playable = studio.player.has_live_arrangement();
    egui::Panel::bottom("arrangement-listening").frame(egui::Frame::NONE).show(ui, |ui| {
        ui.separator();
        ui.add_enabled_ui(studio.player.has_live_arrangement(), |ui| {
            ui.horizontal_wrapped(|ui| {
                let playing = studio.player.controls.playing.load(Ordering::Relaxed);
                if ui.add(crystal_button::secondary(if playing { "Pause" } else { "Play" })).clicked() {
                    if studio.player.seconds() >= studio.player.duration { studio.player.seek(0.); }
                    studio.player.toggle();
                }
                if ui.add(crystal_button::secondary("Stop")).clicked() { studio.player.stop(); }
                let after = studio.player.controls.after.load(Ordering::Relaxed);
                if ui.add(crystal_button::secondary("A · Initial import").selected(!after))
                    .on_hover_text("Compare with the first imported session, before later clip edits. Use the target EQ's Bypass control for an EQ-only comparison.").clicked() {
                    studio.player.controls.after.store(false, Ordering::Relaxed);
                }
                if ui.add(crystal_button::secondary("B · Current tracks").selected(after))
                    .on_hover_text("Hear the current positions, trims, track controls and scoped EQ. A and B are never layered together.").clicked() {
                    studio.player.controls.after.store(true, Ordering::Relaxed);
                }
                ui.label(format!("{:.2} / {:.2} s", studio.player.seconds(), studio.player.duration));
            });
            ui.horizontal_wrapped(|ui| {
                let range = selection.filter(|range| range.end_frame <= duration
                    && range.end_frame.saturating_sub(range.start_frame) as f64 >= rate * 0.1);
                let looping = studio.arrangement.audition_loop.is_some();
                if ui.add_enabled(looping || range.is_some(), crystal_button::secondary("Loop selection").selected(looping))
                    .on_hover_text("Repeat the chosen time range while listening. At least 0.1 seconds. Export is unchanged.").clicked() {
                    studio.arrangement.audition_loop = if looping { None } else { range };
                }
                if ui.add_enabled(!studio.busy() && duration > 0 && studio.arrangement.reference.is_some(),
                    crystal_button::secondary("Match A/B loudness").selected(matched))
                    .on_hover_text("Measure up to 30 seconds of the selection or shared song time. Only listening volume changes.").clicked() {
                    if matched { studio.arrangement.audition_match = None; }
                    else { studio.measure_arrangement_match(ui.ctx()); }
                }
                if let Some(range) = studio.arrangement.audition_loop {
                    ui.small(format!("Loop {:.2}–{:.2} s", range.start_frame as f64 / rate, range.end_frame as f64 / rate));
                }
                if let Some((_, _, levels)) = studio.arrangement.audition_match {
                    ui.small(format!("Matched {:.2}–{:.2} s", levels.range.start_frame as f64 / rate, levels.range.end_frame as f64 / rate));
                }
                ui.label("Listening volume");
                ui.add(CrystalSlider::new(&mut studio.volume, 0. ..=1.).show_value(false));
                if studio.player.arrangement_preparing() { ui.spinner(); ui.small("Preparing latest clip edit…"); }
                else { ui.colored_label(theme::SLIME, "Live tracks"); }
            });
        });
        if studio.busy() {
            ui.horizontal_wrapped(|ui| {
                ui.spinner(); ui.add(egui::ProgressBar::new(studio.progress).desired_width(130.));
                if ui.add(crystal_button::secondary("Cancel")).clicked() { studio.cancel(); }
            });
        }
        if ui.ctx().viewport_rect().height() >= 800. {
            ui.add(egui::Label::new(egui::RichText::new(&studio.status).small().color(theme::MUTED)).wrap());
        }
    });
    if playable {
        let requested = studio.arrangement.audition_loop.map(|range| {
            (
                range.start_frame as f64 / rate,
                range.end_frame as f64 / rate,
            )
        });
        if studio.player.loop_range() != requested
            && let Err(error) = studio.player.set_loop(requested)
        {
            studio.arrangement.audition_loop = None;
            let _ = studio.player.set_loop(None);
            studio.error = Some(error.to_string());
        }
    }
    studio
        .player
        .controls
        .volume
        .store(studio.volume.to_bits(), Ordering::Relaxed);
    studio.player.controls.matched.store(
        studio.arrangement.audition_match.is_some(),
        Ordering::Relaxed,
    );
}
