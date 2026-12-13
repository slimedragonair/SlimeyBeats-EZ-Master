use super::*;
use crate::{audio::Audio, config::Settings, preview, profiles};
use serde_json::json;
use std::path::Path;

fn source(peak: f32) -> Audio {
    Audio::new(
        (0..48000).map(|i| peak * (i as f32 * 0.12).sin()).collect(),
        48000,
        1,
    )
    .unwrap()
}

#[test]
fn automatic_target_survives_configuration_replacement_and_manual_eq() {
    let profile = profiles::resolve("neutral", Path::new(".")).unwrap();
    let input = source(0.001);
    let mut settings = Settings {
        match_loudness: true,
        ..Default::default()
    };
    let reference = crate::analysis::analyze(&source(0.1), &profile).unwrap();
    let master = preview::master(
        &input,
        &settings,
        &profile,
        Some(&reference),
        "quiet",
        &|_, _| {},
        &|| false,
    )
    .unwrap();
    settings.eq_output_db = -3.;
    let (_, _, report) =
        preview::resolve_eq(&master.raw, &settings, &profile, &master.report, &|| false).unwrap();
    let decision = Decision::read(&report);
    assert_eq!(decision.requested, profile["lufs"][&settings.mode].as_f64());
    assert_eq!(decision.reference, Some(reference.metrics.integrated_lufs));
    assert_eq!(decision.gain_cap, Some(18.));
    assert_eq!(
        report.target_lufs,
        report.input.metrics.integrated_lufs + 18.
    );
    assert!(report.output.metrics.integrated_lufs < report.limiter.out_lufs - 2.);
    assert!(decision.guidance(&report, false, false).contains("Quieter"));
    assert!(
        decision
            .guidance(&report, true, false)
            .contains("Re-master")
    );
    assert!(
        decision
            .guidance(&report, false, true)
            .contains("Previous readings")
    );
}

#[test]
fn skipped_and_legacy_reports_do_not_invent_limiter_readings_or_requested_targets() {
    let profile = profiles::resolve("neutral", Path::new(".")).unwrap();
    let mut report = preview::master(
        &source(0.),
        &Settings::default(),
        &profile,
        None,
        "silent",
        &|_, _| {},
        &|| false,
    )
    .unwrap()
    .report;
    let decision = Decision::read(&report);
    assert!(decision.skipped);
    assert!(
        decision
            .guidance(&report, false, false)
            .contains("Makeup skipped")
    );
    report.log.clear();
    let mut old: Report = serde_json::from_value(json!(report)).unwrap();
    assert!(Decision::read(&old).skipped);
    assert!(Decision::read(&old).requested.is_none());
    old.safety_attempts = 1;
    old.configuration["target_lufs"] = json!(-16.);
    let decision = Decision::read(&old);
    assert_eq!(decision.requested, Some(-16.));
    assert!(
        decision
            .guidance(&old, false, false)
            .contains("Peak or gain")
    );
}

#[test]
fn delivery_reports_conversion_and_retry_without_filling_missing_measurements() {
    let file = json!({"format":"mp3","sample_rate":44100,"encode_passes":2,
        "decoded_metrics":{"true_peak_dbtp":-1.23}});
    let line = delivery(&file, 48000);
    assert!(line.contains("48000 → 44100 Hz"));
    assert!(line.contains("Peak trim (2 passes)"));
    assert!(line.contains("unavailable · -1.23 dBTP"));
}
