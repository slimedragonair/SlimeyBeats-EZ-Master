use super::*;
use crate::{analysis, audio::Audio, dsp::biquad};
use std::{f64::consts::TAU, path::Path};

fn measured_fixture() -> (Analysis, Value) {
    let mut profile = profiles::resolve("neutral", Path::new(".")).unwrap();
    profile["tonal_db"] = serde_json::json!(vec![0.; 10]);
    let samples = (0..48000)
        .map(|i| (0.1 * (TAU * 440. * i as f64 / 48000.).sin()) as f32)
        .collect();
    let mut measured =
        analysis::analyze(&Audio::new(samples, 48000, 1).unwrap(), &profile).unwrap();
    measured.valid.fill(true);
    measured.spectrum.cutoff_hz = None;
    measured.spectrum.high_frequency = None;
    (measured, profile)
}

#[test]
fn smooth_tilt_profile_only_mismatch_and_small_peaks_do_not_offer_a_curve() {
    let (mut measured, profile) = measured_fixture();
    for measured_db in [
        vec![0., 2., 4., 6., 8., 10., 12., 14., 16., 18.],
        vec![0., 0., 0., 0., 0., 3., 0., 0., 0., 0.],
    ] {
        measured.measured_db = measured_db;
        for mode in ["streaming_safe", "loud"] {
            let proposal = mastering_proposal(&measured, &profile, mode).unwrap();
            assert!(proposal.no_change);
            assert!(proposal.bands.iter().all(|b| b.gain == 0.));
            assert!(proposal.notes[0].starts_with("No change recommended"));
        }
    }
}

#[test]
fn a_clear_peak_is_cut_and_gentler_scales_without_turning_it_into_a_boost() {
    let (mut measured, profile) = measured_fixture();
    measured.measured_db.fill(0.);
    measured.measured_db[5] = 12.;
    let standard = mastering_proposal(&measured, &profile, "loud").unwrap();
    let gentle = mastering_proposal(&measured, &profile, "streaming_safe").unwrap();
    assert!(!gentle.no_change);
    assert!(standard.bands[3].gain < -1.5);
    assert!(gentle.bands[3].gain < -1.);
    assert!(gentle.bands[3].gain > standard.bands[3].gain);
    assert!(gentle.bands.iter().all(|b| b.gain <= 0.));
    assert_eq!(gentle.combined_limit_db, Some(1.5));
    assert_eq!(standard.combined_limit_db, None);
}

#[test]
fn gentler_detects_a_measured_octave_peak_between_slider_centers() {
    let (mut measured, profile) = measured_fixture();
    measured.measured_db = vec![-15., -5., -6., -14., -9., 0., -5., -8., -14., -20.];
    let proposal = mastering_proposal(&measured, &profile, "streaming_safe").unwrap();
    assert!(!proposal.no_change);
    assert!(proposal.bands[3].gain < -1.);
    assert_eq!(proposal.bands[3].freq, 800.);
}

#[test]
fn shared_cap_holds_at_dc_nyquist_and_through_overlapping_default_filters() {
    for rate in [32_000, 44_100, 48_000, 96_000] {
        let mut bands = default_eq();
        for band in &mut bands {
            band.gain = if band.kind == "low_shelf" { 0. } else { -2.5 };
        }
        policy::cap_gentle(&mut bands);
        let filters: Vec<_> = bands
            .iter()
            .map(|band| biquad::from_band(band, rate))
            .collect();
        for i in 0..=8192 {
            let freq = i as f64 / 8192. * rate as f64 / 2.;
            let db = filters
                .iter()
                .map(|filter| filter.response_db(freq, rate))
                .sum::<f64>();
            assert!(db.abs() <= 1.5000001, "{rate} Hz / {freq} Hz: {db}");
        }
    }
}
