//! Explain the measured revision, never today's controls as yesterday's intent.
use crate::{
    gui::{app::MasterCraftApp, theme},
    report::Report,
};
use eframe::egui::{self, RichText};
use serde_json::Value;

struct Decision {
    requested: Option<f64>,
    reference: Option<f64>,
    gain_cap: Option<f64>,
    skipped: bool,
}

impl Decision {
    fn read(report: &Report) -> Self {
        let stage = report
            .log
            .iter()
            .find(|s| s.detail.get("target_decision").is_some());
        let detail = stage.map_or(&Value::Null, |s| &s.detail);
        let target = &detail["target_decision"];
        Self {
            requested: target["requested_lufs"]
                .as_f64()
                .or_else(|| report.configuration["target_lufs"].as_f64()),
            reference: target["reference_lufs"].as_f64(),
            gain_cap: target["max_makeup_db"]
                .as_f64()
                .filter(|_| target["gain_limited"] == true),
            // Earlier native reports used zero attempts and an empty chain here.
            skipped: detail["makeup_skipped"] == true
                || (report.safety_attempts == 0 && report.log.is_empty()),
        }
    }

    fn guidance(&self, report: &Report, stale: bool, dirty: bool) -> String {
        if stale {
            return "Previous master · Re-master to apply the new direction or reference.".into();
        }
        if dirty {
            return "Live EQ · Previous readings. Wait for the full-track measurement.".into();
        }
        if self.skipped {
            return "Silent or very short input · Makeup skipped. Check the source and duration."
                .into();
        }
        if let Some(cap) = self.gain_cap {
            let state = if self
                .requested
                .is_some_and(|v| report.output.metrics.integrated_lufs < v)
            {
                "Quieter than requested"
            } else {
                "Target reduced"
            };
            return format!("{state} · Gain cap {cap:+.1} dB. Check the input level.");
        }
        if !report.limiter.reachable {
            return "Peak or gain limits affected the automatic pass. Compare attacks at matched level.".into();
        }
        if self.reference.is_some() {
            return "Reference loudness selected. Compare A/B at matched level.".into();
        }
        "Preview ready · Compare A/B at matched level.".into()
    }
}

fn reading(value: Option<f64>, unit: &str) -> String {
    value
        .filter(|v| v.is_finite())
        .map_or_else(|| "unavailable".into(), |v| format!("{v:.2} {unit}"))
}

fn rate_change(from: u32, to: u32) -> String {
    match (from, to) {
        (_, 0) => "rate unavailable".into(),
        (0, _) => format!("{to} Hz"),
        _ if from == to => format!("{to} Hz"),
        _ => format!("{from} → {to} Hz"),
    }
}

pub(super) fn delivery(export: &Value, rate: u32) -> String {
    let measured = &export["decoded_metrics"];
    let output = export["sample_rate"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    let mut line = format!(
        "Decoded {} · {} · {} · {}",
        export["format"].as_str().unwrap_or("file").to_uppercase(),
        reading(measured["integrated_lufs"].as_f64(), "LUFS"),
        reading(measured["true_peak_dbtp"].as_f64(), "dBTP"),
        rate_change(rate, output),
    );
    if let Some(passes) = export["encode_passes"].as_u64().filter(|p| *p > 1) {
        line.push_str(&format!(" · Peak trim ({passes} passes)"));
    }
    line
}

pub(super) fn show(app: &MasterCraftApp, ui: &mut egui::Ui, report: &Report) {
    let decision = Decision::read(report);
    let stale = app.mastering_direction_changed();
    let alert = stale
        || app.eq_dirty
        || decision.skipped
        || decision.gain_cap.is_some()
        || !report.limiter.reachable;
    let summary = decision.guidance(report, stale, app.eq_dirty);
    let preview = &report.output;
    let rate = rate_change(report.input.sample_rate, preview.sample_rate);
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 20.;
        ui.spacing_mut().item_spacing.y = 3.;
        ui.label(RichText::new(summary).strong().color(if alert {
            theme::BONE
        } else {
            theme::SLIME
        }));
        egui::CollapsingHeader::new(format!("Preview levels & delivery · {rate}"))
            .id_salt(("master-outcome", app.tab))
            .show(ui, |ui| {
                ui.label(format!(
                    "Requested · {}",
                    reading(decision.requested, "LUFS")
                ));
                if let Some(reference) = decision.reference {
                    ui.label(format!("Reference · {reference:.2} LUFS"));
                }
                if decision.skipped {
                    ui.label("Effective target · not applied (peak guard only)");
                } else {
                    let reason = if decision.gain_cap.is_some() {
                        " · gain limited"
                    } else {
                        ""
                    };
                    ui.label(format!(
                        "Effective target · {:.2} LUFS{reason}",
                        report.target_lufs
                    ));
                    let limits = if report.limiter.reachable {
                        ""
                    } else {
                        " · peak or gain limits"
                    };
                    ui.label(format!(
                        "Before manual EQ · {:.2} LUFS · {:.2} dBTP{limits}",
                        report.limiter.out_lufs, report.limiter.out_tp_dbtp
                    ));
                }
                let label = if stale || app.eq_dirty {
                    "Previous preview"
                } else {
                    "Measured preview"
                };
                ui.label(format!(
                    "{label} · {:.2} LUFS · {:.2} dBTP · Ceiling {:.2} dBTP",
                    preview.metrics.integrated_lufs,
                    preview.metrics.true_peak_dbtp,
                    report.ceiling_dbtp
                ));
                ui.label(format!(
                    "Loudness range (LRA) · {:.1} LU · Crest factor {:.1} dB",
                    preview.metrics.lra_lu, preview.metrics.crest_db
                ));
                if let Some(trim) = report.configuration["eq_final_trim_db"]
                    .as_f64()
                    .filter(|v| *v < 0.)
                {
                    ui.label(format!("Final EQ peak trim · {trim:.2} dB"));
                }
                let selected = match app.settings.output_sr {
                    0 => preview.sample_rate,
                    rate => rate,
                };
                ui.label(format!(
                    "Planned export · {}",
                    rate_change(preview.sample_rate, selected)
                ));
                if report.exports.is_empty() {
                    ui.small("No decoded file readings yet.");
                }
                for export in &report.exports {
                    ui.label(delivery(export, preview.sample_rate));
                }
            });
    });
}

#[cfg(test)]
#[path = "master_outcome_tests.rs"]
mod tests;
