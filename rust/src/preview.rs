//! Shared native preview/EQ preparation for the desktop UI and MCP companion.
use crate::{
    analysis::{self, Analysis, MeasuredInput},
    audio::Audio,
    clock::Instant,
    config::{Settings, default_eq},
    dsp::{eq_chain::EqParameters, limiter, manual_eq},
    engine,
    report::Report,
};
use anyhow::{Result, ensure};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone)]
pub struct Preview {
    pub raw: Arc<Audio>,
    pub raw_analysis: Arc<Analysis>,
    pub audio: Arc<Audio>,
    pub parameters: EqParameters,
    pub report: Report,
}

pub fn master(
    input: &Audio,
    settings: &Settings,
    profile: &Value,
    reference: Option<&Analysis>,
    file: &str,
    progress: &dyn Fn(f32, &str),
    cancel: &dyn Fn() -> bool,
) -> Result<Preview> {
    let automatic = automatic_settings(settings);
    let mastered = engine::master(
        input, &automatic, profile, reference, file, progress, cancel,
    )?;
    prepare_automatic(mastered, settings, profile, cancel)
}

pub fn master_analyzed(
    input: &MeasuredInput,
    settings: &Settings,
    reference: Option<&Analysis>,
    file: &str,
    progress: &dyn Fn(f32, &str),
    cancel: &dyn Fn() -> bool,
) -> Result<Preview> {
    let automatic = automatic_settings(settings);
    let mastered = engine::master_analyzed(input, &automatic, reference, file, progress, cancel)?;
    prepare_automatic(mastered, settings, input.profile(), cancel)
}

fn automatic_settings(settings: &Settings) -> Settings {
    Settings {
        manual_eq: default_eq(),
        eq_output_db: 0.,
        ..settings.clone()
    }
}

fn prepare_automatic(
    mut mastered: engine::Mastered,
    settings: &Settings,
    profile: &Value,
    cancel: &dyn Fn() -> bool,
) -> Result<Preview> {
    settings.validate()?;
    ensure!(!cancel(), "Cancelled");
    let start = Instant::now();
    mastered.report.configuration = serde_json::to_value(settings)?;
    let raw = Arc::new(mastered.audio);
    let raw_analysis = Arc::new(mastered.report.output.clone());
    let flat_parameters = EqParameters::new(settings, raw.sample_rate, 0.);
    // The engine just measured these exact PCM bytes. Share them only when EQ
    // is inactive and the ordinary final peak guard would apply zero trim.
    let peak = raw_analysis.metrics.true_peak_dbtp;
    let (audio, parameters, report) = if !flat_parameters.active()
        && peak.is_finite()
        && limiter::guard_trim(peak, settings.ceiling_dbtp) == 0.
    {
        record_eq(&mut mastered.report, settings, 0., 0., true)?;
        mastered.report.processing_seconds += start.elapsed().as_secs_f64();
        (raw.clone(), flat_parameters, mastered.report)
    } else {
        let (audio, parameters, report) =
            resolve_eq(&raw, settings, profile, &mastered.report, cancel)?;
        (Arc::new(audio), parameters, report)
    };
    Ok(Preview {
        raw,
        raw_analysis,
        audio,
        parameters,
        report,
    })
}

pub fn resolve_eq(
    raw: &Audio,
    settings: &Settings,
    profile: &Value,
    report: &Report,
    cancel: &dyn Fn() -> bool,
) -> Result<(Audio, EqParameters, Report)> {
    settings.validate()?;
    let start = Instant::now();
    let rendered = manual_eq::render(raw, settings, cancel)?;
    ensure!(!cancel(), "Cancelled");
    let mut report = report.clone();
    report.output = analysis::analyze(&rendered.audio, profile)?;
    ensure!(!cancel(), "Cancelled");
    record_eq(
        &mut report,
        settings,
        rendered.hold_gain_db,
        rendered.trim_db,
        rendered.converged,
    )?;
    report.processing_seconds += start.elapsed().as_secs_f64();
    Ok((rendered.audio, rendered.parameters, report))
}

fn record_eq(
    report: &mut Report,
    settings: &Settings,
    hold_db: f64,
    trim_db: f64,
    converged: bool,
) -> Result<()> {
    // EQ revisions must not attribute newly selected automatic settings to an
    // existing master that has not been re-mastered with those settings.
    report.configuration["manual_eq"] = serde_json::to_value(&settings.manual_eq)?;
    report.configuration["eq_output_db"] = settings.eq_output_db.into();
    report.configuration["eq_hold_loudness"] = settings.eq_hold_loudness.into();
    report.configuration["ceiling_dbtp"] = settings.ceiling_dbtp.into();
    report.configuration["eq_hold_gain_db"] = hold_db.into();
    report.configuration["eq_final_trim_db"] = trim_db.into();
    report.ceiling_dbtp = settings.ceiling_dbtp;
    report.exports.clear();
    report
        .notes
        .retain(|note| !note.starts_with("Manual EQ:") && !note.starts_with("Manual EQ preview"));
    let state = if converged {
        "resolved"
    } else {
        "limited by the peak/gain constraints"
    };
    report.notes.push(format!(
        "Manual EQ: shared streaming processor; hold {hold_db:.2} dB, final peak trim {trim_db:.3} dB, loudness hold {state}."
    ));
    Ok(())
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
