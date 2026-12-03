//! Run the actual native arrangement source without opening an output device.
use super::*;
use crate::studio::arrangement::{
    AuditionMatch, FrameRange, match_range, reference_loudness, rendered_loudness,
};

fn capture(source: &mut ABSource, frames: usize, rate: u32) -> Audio {
    Audio::new(
        (0..frames * source.channels)
            .map(|_| source.next().unwrap())
            .collect(),
        rate,
        source.channels,
    )
    .unwrap()
}

#[test]
fn matched_loop_preserves_playback_position_and_raw_render() {
    let (doc, assets, options, before) = data(48_000, 2);
    let range = match_range(
        48_000,
        before.frames() as u64,
        Some(FrameRange {
            start_frame: 9_600,
            end_frame: 33_600,
        }),
    )
    .unwrap();
    let levels = AuditionMatch::new(
        reference_loudness(&before, range).unwrap(),
        rendered_loudness(&doc, &assets, &options, range, &|| false).unwrap(),
        range,
    );
    assert_eq!(levels.after_gain, 1.);
    assert!(levels.before_gain < 0.5);
    let raw = render(&doc, &assets, &options, &|| false).unwrap();
    let (player, mut source) = load(&doc, &assets, &options, before);
    player.set_match(levels.before_lufs, levels.after_lufs);
    player.controls.matched.store(true, Ordering::Relaxed);
    player.set_loop(Some((0.2, 0.7))).unwrap();
    advance(&mut source, 1);
    wait_prepared(&player, &mut source);
    let mut wraps = 0;
    let mut prior = 0;
    for _ in 0..96_000 {
        advance(&mut source, 1);
        let at = player.controls.position.load(Ordering::Relaxed);
        assert!((9_600..=33_600).contains(&at), "{at}");
        if at < prior {
            wraps += 1;
        }
        prior = at;
        if source.arrangement.as_ref().unwrap().seeking() {
            wait_prepared(&player, &mut source);
        }
    }
    assert!(wraps >= 3, "{wraps}");
    assert!(player.controls.playing.load(Ordering::Relaxed));
    player.set_loop(None).unwrap();
    for after in [false, true] {
        player.controls.after.store(after, Ordering::Relaxed);
        player.seek(0.);
        advance(&mut source, 1);
        wait_prepared(&player, &mut source);
        advance(&mut source, 6_000);
        let audio = capture(&mut source, 26_000, 48_000);
        let measured = crate::meters::integrated(&audio).unwrap();
        assert!(
            (measured - levels.after_lufs).abs() < 0.4,
            "{after}: {measured} vs {levels:?}"
        );
    }
    assert_eq!(
        raw.samples,
        render(&doc, &assets, &options, &|| false).unwrap().samples
    );
}

#[test]
#[ignore = "Requires the owner's untracked Runecore fixture"]
fn runecore_native_loop_and_listening_match() {
    let path =
        std::env::var_os("SLIMEYBEATS_RUNEOCORE_FIXTURE").expect("Provide local Runecore WAV");
    let audio = Arc::new(crate::audio::load(std::path::Path::new(&path)).unwrap());
    let rate = audio.sample_rate;
    let mut original = Arrangement::new(rate, audio.channels);
    let mut lane = Lane::new("runecore", "Runecore");
    lane.clips
        .push(clip("clip", "audio", audio.frames() as u64));
    original.lanes.push(lane);
    let assets = AssetLibrary::from([("audio".into(), audio.clone())]);
    let options = RenderOptions {
        protect_peaks: false,
        ..Default::default()
    };
    let current = crate::studio::arrangement::apply_edit(
        &original,
        &crate::studio::arrangement::Edit::SetClipGain {
            clip_id: "clip".into(),
            gain_db: -6.,
        },
        &assets,
    )
    .unwrap();
    let range = FrameRange {
        start_frame: u64::from(rate) * 30,
        end_frame: u64::from(rate) * 32,
    };
    let levels = AuditionMatch::new(
        reference_loudness(&audio, range).unwrap(),
        rendered_loudness(&current, &assets, &options, range, &|| false).unwrap(),
        range,
    );
    assert!(
        (levels.before_lufs - levels.after_lufs - 6.).abs() < 0.05,
        "{levels:?}"
    );
    let (player, mut source) = load(&current, &assets, &options, audio);
    player.set_loop(Some((30., 32.))).unwrap();
    player.set_match(levels.before_lufs, levels.after_lufs);
    player.controls.matched.store(true, Ordering::Relaxed);
    let mut heard = Vec::new();
    for side in [false, true] {
        player.seek(30.);
        player.controls.after.store(side, Ordering::Relaxed);
        advance(&mut source, 1);
        wait_prepared(&player, &mut source);
        advance(&mut source, rate as usize / 10);
        let output = capture(&mut source, rate as usize, rate);
        heard.push(crate::meters::integrated(&output).unwrap());
        for _ in 0..12 {
            advance(&mut source, rate as usize / 8);
            wait_prepared(&player, &mut source);
        }
        let position = player.seconds();
        assert!((30. ..32.).contains(&position), "{position}");
        assert!(player.controls.playing.load(Ordering::Relaxed));
    }
    assert!((heard[0] - heard[1]).abs() < 0.1, "{heard:?}");
    println!(
        "Runecore native A {:.2} LUFS, B {:.2} LUFS, listening attenuation {:.2} dB; matched capture {heard:?}",
        levels.before_lufs,
        levels.after_lufs,
        20. * levels.before_gain.log10()
    );
}
