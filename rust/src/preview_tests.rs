use super::*;
use crate::{meters, profiles};
use std::{f64::consts::TAU, path::Path};

fn seed(channels: usize, peak: f64) -> (engine::Mastered, Value) {
    let profile = profiles::resolve("neutral", Path::new(".")).unwrap();
    let settings = Settings::default();
    let input = Audio::new(
        (0..12_000)
            .flat_map(|frame| {
                let phase = TAU * 947. * frame as f64 / 48_000.;
                (0..channels)
                    .map(move |channel| (peak * (phase + 0.3 * channel as f64).sin()) as f32)
            })
            .collect(),
        48_000,
        channels,
    )
    .unwrap();
    let mut measured = engine::master(
        &input,
        &settings,
        &profile,
        None,
        "fixture",
        &|_, _| {},
        &|| false,
    )
    .unwrap();
    measured.report.output = analysis::analyze(&input, &profile).unwrap();
    measured.audio = input;
    (measured, profile)
}

fn assert_exact_render(
    mastered: engine::Mastered,
    profile: Value,
    settings: Settings,
    shares_pcm: bool,
) {
    let mut reference_report = mastered.report.clone();
    reference_report.configuration = serde_json::to_value(&settings).unwrap();
    let (old_audio, old_params, mut old_report) = resolve_eq(
        &mastered.audio,
        &settings,
        &profile,
        &reference_report,
        &|| false,
    )
    .unwrap();
    let mut candidate = prepare_automatic(mastered, &settings, &profile, &|| false).unwrap();
    assert_eq!(Arc::ptr_eq(&candidate.raw, &candidate.audio), shares_pcm);
    assert!(
        candidate
            .audio
            .samples
            .iter()
            .zip(&old_audio.samples)
            .all(|(actual, expected)| actual.to_bits() == expected.to_bits())
    );
    assert_eq!(candidate.audio.frames(), old_audio.frames());
    assert_eq!(candidate.parameters, old_params);
    old_report.processing_seconds = 0.;
    candidate.report.processing_seconds = 0.;
    assert_eq!(
        serde_json::to_value(&candidate.report).unwrap(),
        serde_json::to_value(old_report).unwrap()
    );
    assert!(meters::measure(&candidate.audio).unwrap().true_peak_dbtp <= settings.ceiling_dbtp);
}

#[test]
fn flat_preview_shares_already_measured_mono_and_stereo_without_changing_output() {
    for channels in [1, 2] {
        let (mastered, profile) = seed(channels, 0.3);
        assert_exact_render(mastered, profile, Settings::default(), true);
    }
}

#[test]
fn active_eq_or_required_peak_trim_uses_the_full_preview_path() {
    let (mastered, profile) = seed(2, 0.55);
    // A flat curve can still require the guard's margin even below the ceiling.
    let peak = mastered.report.output.metrics.true_peak_dbtp;
    assert!((-11.9..-0.1).contains(&peak), "fixture peak: {peak}");
    let settings = Settings {
        ceiling_dbtp: peak + 0.04,
        ..Default::default()
    };
    assert_exact_render(mastered, profile, settings, false);

    let (mastered, profile) = seed(2, 0.3);
    let mut settings = Settings::default();
    settings.manual_eq[4].gain = 2.;
    assert_exact_render(mastered, profile, settings, false);
}

#[test]
fn cancel_and_invalid_eq_fail_before_a_flat_preview_can_commit() {
    let (mastered, profile) = seed(1, 0.3);
    assert!(prepare_automatic(mastered, &Settings::default(), &profile, &|| true).is_err());
    let (mastered, profile) = seed(1, 0.3);
    let mut settings = Settings::default();
    settings.manual_eq.clear();
    assert!(prepare_automatic(mastered, &settings, &profile, &|| false).is_err());
}
