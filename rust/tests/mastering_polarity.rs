use mastercraft::{audio::Audio, config::Settings, engine, profiles};
use std::{f64::consts::TAU, path::Path};

fn mix(r: f64) -> Audio {
    let pcm = (0..24000)
        .flat_map(|frame| {
            let t = TAU * frame as f64 / 24000.;
            let center = 0.15 * (1. + r).sqrt() * (440. * t).sin();
            let side = 0.15 * (1. - r).sqrt() * (1570. * t).sin();
            [(center + side) as f32, (center - side) as f32]
        })
        .collect();
    Audio::new(pcm, 24000, 2).unwrap()
}

fn render(input: &Audio, s: &Settings) -> engine::Mastered {
    let profile = profiles::resolve("neutral", Path::new(".")).unwrap();
    engine::master(input, s, &profile, None, "mix.wav", &|_, _| {}, &|| false).unwrap()
}

fn mono_tone(audio: &Audio, frequency: f64) -> f64 {
    let mut sum = (0., 0.);
    for (i, &[l, r]) in audio.samples.as_chunks::<2>().0.iter().enumerate() {
        let phase = TAU * frequency * i as f64 / audio.sample_rate as f64;
        let x = (l + r) as f64;
        sum.0 += x * phase.sin();
        sum.1 += x * phase.cos();
    }
    sum.0.hypot(sum.1) / audio.frames() as f64
}

#[test]
fn cleanup_keeps_center_on_both_sides_of_the_former_threshold() {
    for r in [-0.71, -0.69, 0.3, 1.] {
        let original = mix(r);
        let result = render(&original, &Settings::default());
        assert!(mono_tone(&result.audio, 440.) > 0.01);
        assert!(mono_tone(&result.audio, 1570.) < 0.001);
        assert!(result.report.log.iter().any(|s| s.module == "cleanup"));
        assert!(!result.report.log.iter().any(|s| s.module == "polarity"));
        assert_eq!(original.samples, mix(r).samples);
    }
}

#[test]
fn deliberate_inversion_works_independently_of_cleanup_and_is_undoable() {
    let original = mix(-1.);
    let mut settings = Settings::default();
    settings.disabled.insert("cleanup".into());
    let before = render(&original, &settings);
    assert!(mono_tone(&before.audio, 1570.) < 0.001);
    settings.set_invert_right(true);
    let after = render(&original, &settings);
    assert!(mono_tone(&after.audio, 1570.) > 0.01);
    assert!(after.report.log.iter().any(|s| s.module == "polarity"));
    settings.set_invert_right(false);
    assert_eq!(
        before.audio.samples,
        render(&original, &settings).audio.samples
    );
}
