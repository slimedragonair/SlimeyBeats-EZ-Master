//! Keep the monitor independent from the selected song's processing direction.
use super::{app::MasterCraftApp, theme};
use eframe::egui::{self, RichText};
use std::sync::atomic::Ordering;

pub(super) fn show(app: &mut MasterCraftApp, ui: &mut egui::Ui) {
    let Some((index, result)) = app.current() else {
        return;
    };
    if let Some(stage) = result.report.as_ref().and_then(|report| {
        report
            .log
            .iter()
            .find(|s| s.module == "resonance" && s.detail["adaptive"] == true)
    }) {
        if let Some(t) = stage.detail["peak_seconds"].as_f64() {
            let stamp = format!("{}:{:04.1}", t as usize / 60, t % 60.);
            if ui
                .add_enabled(
                    !app.busy,
                    egui::Button::new(format!("Check resonance at {stamp} · seek")),
                )
                .on_hover_text(
                    "Seek one second before the strongest correction. Play, then compare A and B.",
                )
                .clicked()
            {
                app.player.seek((t - 1.).max(0.));
            }
        } else {
            ui.small("Adaptive resonance · no cut applied");
        }
    }
    if result.before.channels != 2 {
        return;
    }
    let issue = result
        .analysis
        .issues
        .iter()
        .find(|item| item.key == "stereo");
    let warn = issue.is_some_and(|item| item.severity > 0.);
    let mut repair = app.settings.invert_right();
    let monitor = &app.player.controls.monitor_mono;
    let mut mono = monitor.load(Ordering::Relaxed);
    let title = if mono {
        "Stereo check · listening in mono"
    } else if repair {
        "Stereo check · right channel inverted for mastering"
    } else if warn {
        "Stereo check · compare in mono"
    } else {
        "Stereo check"
    };
    egui::CollapsingHeader::new(title).id_salt(("stereo_check",index))
        .default_open(warn || repair)
        .show(ui, |ui| {
            if let Some(item) = issue { ui.small(&item.detail); }
            if ui.checkbox(&mut mono,"Listen in mono · playback only").changed() {
                monitor.store(mono,Ordering::Relaxed);
            }
            ui.small("Compare A and B. Wide effects can cancel by design. Only invert if this recording has reversed polarity.");
            if ui.add_enabled(!app.busy,egui::Checkbox::new(&mut repair,"Invert right on next master · this track")).changed() {
                app.settings.set_invert_right(repair);
            }
            if repair || warn {
                ui.label(RichText::new("Master to preview. Uncheck and re-master to undo.").color(theme::MUTED));
            }
        });
}

pub(super) fn resonance_control(app: &mut MasterCraftApp, ui: &mut egui::Ui) {
    let modules = &mut app.settings.modules;
    let mut enabled = modules["resonance"]["adaptive"].as_bool().unwrap_or(false);
    if ui.checkbox(&mut enabled,"Adaptive resonance · preview").on_hover_text("Target intermittent resonances only while active. Turn off and re-master for the classic fixed cuts. Requires the resonance module.").changed() {
        if enabled {
            modules["resonance"]["adaptive"] = true.into();
        } else if let Some(config) = modules["resonance"].as_object_mut() {
            config.remove("adaptive");
            if config.is_empty() { modules.as_object_mut().unwrap().remove("resonance"); }
        }
    }
}
