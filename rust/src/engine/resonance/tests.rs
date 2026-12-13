use super::*;
use crate::{analysis, engine::chain, profiles};
use std::f64::consts::TAU;

fn settings() -> Settings {
    Settings {
        modules: json!({"resonance":{"adaptive":true}}),
        ..Default::default()
    }
}

fn fixture(rate: u32, level: impl Fn(f64) -> f64) -> Audio {
    let samples = (0..rate * 3)
        .map(|i| {
            let t = i as f64 / rate as f64;
            (0.12 * (TAU * 1000. * t).sin() + (0.003 + level(t)) * (TAU * 3080. * t).sin()) as f32
        })
        .collect();
    Audio::new(samples, rate, 1).unwrap()
}

fn burst(t: f64) -> f64 {
    if (1.0..1.5).contains(&t) {
        0.15 * (TAU * t).sin().powi(2)
    } else {
        0.
    }
}

fn relative_db(audio: &Audio, start: f64) -> f64 {
    let rate = audio.sample_rate as f64;
    let offset = (start * rate) as usize;
    let amplitude = |hz: f64| {
        audio
            .samples
            .chunks_exact(audio.channels)
            .skip(offset)
            .take((0.1 * rate) as usize)
            .enumerate()
            .map(|(i, frame)| frame[0] as f64 * (TAU * hz * i as f64 / rate).sin())
            .sum::<f64>()
            .abs()
    };
    20. * (amplitude(3080.) / amplitude(1000.)).log10()
}

#[test]
fn brief_and_repeated_peaks_leave_the_attack_and_clean_passages_alone() {
    for rate in [8000, 44100, 48000, 96000] {
        let source = fixture(rate, |t| burst(t) + 0.75 * burst(t - 1.));
        let mut audio = source.clone();
        let detail = apply(&mut audio, &settings(), 1., &mut vec![], &|| false).unwrap();
        let filters = detail["filters"].as_array().unwrap();
        assert_eq!(filters.len(), 1, "{detail}");
        assert_eq!(filters[0]["mode"], "intermittent");
        assert!(filters[0]["prominence_db"].as_f64().unwrap() > 8.);
        assert!((0.1..0.4).contains(&filters[0]["active_fraction"].as_f64().unwrap()));
        assert!((1.15..1.35).contains(&detail["peak_seconds"].as_f64().unwrap()));
        let attack = rate as usize + rate as usize / 100;
        assert_eq!(source.samples[..attack], audio.samples[..attack]);
        for start in [0.5, 1.9, 2.9] {
            assert!((relative_db(&audio, start) - relative_db(&source, start)).abs() < 0.25);
        }
        for start in [1.2, 2.2] {
            assert!(relative_db(&audio, start) < relative_db(&source, start) - 0.8);
        }
    }
}

#[test]
fn sustained_tone_gets_one_gentle_bell_and_opposite_channels_stay_linked() {
    let source = fixture(24000, |_| 0.1);
    let mut audio = Audio::new(
        source.samples.iter().flat_map(|&x| [x, -x]).collect(),
        24000,
        2,
    )
    .unwrap();
    let log = apply(&mut audio, &settings(), 1., &mut vec![], &|| false).unwrap();
    assert_eq!(log["filters"][0]["mode"], "persistent");
    let change = relative_db(&audio, 0.5) - relative_db(&source, 0.5);
    assert!((-1.01..-0.3).contains(&change), "{change}");
    assert!(
        audio
            .samples
            .as_chunks::<2>()
            .0
            .iter()
            .all(|p| p[0] == -p[1])
    );
}

#[test]
fn right_only_burst_drives_the_same_envelope_on_the_quiet_left_band() {
    let quiet = fixture(24000, |_| 0.);
    let right = fixture(24000, burst);
    let samples = quiet
        .samples
        .iter()
        .zip(right.samples)
        .flat_map(|(&l, r)| [l, r])
        .collect();
    let mut audio = Audio::new(samples, 24000, 2).unwrap();
    let detail = apply(&mut audio, &settings(), 1., &mut vec![], &|| false).unwrap();
    assert_eq!(detail["filters"][0]["mode"], "intermittent");
    assert!(relative_db(&audio, 1.2) < relative_db(&quiet, 1.2) - 0.8);
    assert_eq!(relative_db(&audio, 0.5), relative_db(&quiet, 0.5));
}

#[test]
fn silent_weak_and_fast_events_are_bit_exact_and_have_no_audition_marker() {
    let mut marginal = fixture(24000, |_| 0.097);
    for (i, x) in marginal.samples.iter_mut().enumerate() {
        let phase = TAU * i as f64 / 24000.;
        // A sustained 8 dB difference from both neighbors is still ambiguous.
        *x += (0.04 * ((phase * 2720.).sin() + (phase * 3440.).sin())) as f32;
    }
    for mut audio in [
        marginal,
        Audio::new(vec![0.; 24000], 24000, 1).unwrap(),
        fixture(24000, |_| 0.),
        fixture(24000, |t| if (1.0..1.01).contains(&t) { 0.2 } else { 0. }),
    ] {
        let before = audio.samples.clone();
        let detail = apply(&mut audio, &settings(), 1., &mut vec![], &|| false).unwrap();
        assert_eq!(
            detail,
            json!({"adaptive":true,"filters":[],"peak_seconds":null})
        );
        assert_eq!(audio.samples, before);
    }
}

#[test]
fn overlapping_intermittent_bells_obey_a_tight_custom_budget() {
    let mut audio = fixture(48000, burst);
    for (i, x) in audio.samples.iter_mut().enumerate() {
        let t = i as f64 / 48000.;
        *x += (0.7 * burst(t) * (TAU * 3720. * t).sin()) as f32;
    }
    let mut s = settings();
    s.modules["dynamic_eq"] = json!({"total_cut_max_db":1.});
    let mut filters = vec![];
    apply(&mut audio, &s, 1., &mut filters, &|| false).unwrap();
    assert_eq!(filters.len(), 2, "{filters:?}");
    let worst = (2000..=8000)
        .map(|hz| -tonal_correction::response(&filters, audio.sample_rate, hz as f64))
        .fold(0., f64::max);
    assert!((0.95..=1.001).contains(&worst), "{worst}");
}

#[test]
fn adaptive_and_dynamic_cuts_share_static_headroom() {
    let mut audio = fixture(24000, burst);
    let profile = profiles::builtin().remove("neutral").unwrap();
    let mut report = analysis::analyze(&audio, &profile).unwrap();
    report
        .issues
        .iter_mut()
        .find(|i| i.key == "harshness")
        .unwrap()
        .severity = 80.;
    let mut s = settings();
    s.modules["resonance"]["max_db"] = json!(0.9);
    let mut filters = vec![EqBand {
        kind: "bell".into(),
        freq: 3100.,
        gain: -1.5,
        q: 0.9,
        on: true,
    }];
    biquad::from_band(&filters[0], audio.sample_rate).apply(&mut audio);
    apply(&mut audio, &s, 1., &mut filters, &|| false).unwrap();
    assert_eq!(filters.len(), 2);
    let bands = planning::dynamic_bands(&report, &s, &profile, 1., &filters);
    let harsh = bands.iter().find(|b| b.lo == 2000.).unwrap();
    assert!((0.59..0.65).contains(&harsh.max_cut));
    for hz in 2000..=5000 {
        let response = tonal_correction::response(&filters, audio.sample_rate, hz as f64);
        assert!(harsh.max_cut - response <= 3.001);
    }
}

#[test]
fn no_budget_zero_strength_and_cancellation_never_start_a_cut() {
    let source = fixture(24000, burst);
    for (strength, limit, budget) in [(0., 4, 3.), (1., 0, 3.), (1., 4, 0.)] {
        let mut audio = source.clone();
        let mut s = settings();
        s.modules["resonance"]["max_notches"] = json!(limit);
        s.modules["dynamic_eq"] = json!({"total_cut_max_db":budget});
        let log = apply(&mut audio, &s, strength, &mut vec![], &|| false).unwrap();
        assert_eq!(audio.samples, source.samples);
        assert_eq!(log["filters"], json!([]));
    }
    let mut audio = source.clone();
    assert!(apply(&mut audio, &settings(), 1., &mut vec![], &|| true).is_err());
    assert_eq!(audio.samples, source.samples);
}

#[test]
fn chain_keeps_legacy_fixed_bells_unless_explicitly_opted_in() {
    let source = fixture(16000, burst);
    let profile = profiles::builtin().remove("neutral").unwrap();
    let mut analysis = analysis::analyze(&source, &profile).unwrap();
    // Pin the legacy averaged-spectrum input independently of FFT bin rounding.
    analysis.spectrum.freqs = vec![2200., 2400., 2700., 3080., 3300., 3500., 3800.];
    analysis.spectrum.db = vec![-40., -40., -40., -30., -40., -40., -40.];
    let render = |module| {
        let s = Settings {
            disabled: crate::config::MODULES
                .iter()
                .filter(|&&m| m != "resonance")
                .map(|m| m.to_string())
                .collect(),
            modules: json!({"resonance":module}),
            ..Default::default()
        };
        let context = chain::ChainContext {
            settings: &s,
            profile: &profile,
            input_analysis: &analysis,
            reference: None,
            hits: &[],
            protect: &[],
            target: -18.,
            intensity: 1.,
            cancel: &|| false,
            progress: &|_, _| {},
        };
        let (audio, stages, info) = chain::run(&source, &context).unwrap();
        assert!(info.out_tp_dbtp <= s.ceiling_dbtp + 0.01);
        let detail = stages
            .into_iter()
            .find(|stage| stage.module == "resonance")
            .map(|stage| stage.detail);
        (audio, detail)
    };
    let (legacy, detail) = render(json!({}));
    assert_eq!(
        detail.unwrap(),
        json!({"filters":[{"type":"bell","freq":3080.,"gain":-4.,"q":5.,"on":true}]})
    );
    assert_eq!(legacy.samples, render(json!({"adaptive":false})).0.samples);
    let (bypass, detail) = render(json!({"adaptive":true, "enabled":false}));
    assert!(detail.is_none());
    let (adaptive, detail) = render(json!({"adaptive":true}));
    assert_eq!(detail.unwrap()["adaptive"], true);
    assert!(relative_db(&legacy, 0.5) < relative_db(&bypass, 0.5) - 3.);
    assert!((relative_db(&adaptive, 0.5) - relative_db(&bypass, 0.5)).abs() < 0.25);
    assert!(relative_db(&adaptive, 1.2) < relative_db(&bypass, 1.2) - 0.8);
}
