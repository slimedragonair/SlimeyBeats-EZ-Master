use crate::{audio::Audio, dsp::biquad::Biquad};
use anyhow::{Result, ensure};

const ATTACK_SECONDS: f64 = 0.012;
const RELEASE_SECONDS: f64 = 0.045;

// Crossfade a fixed, stable bell. Stereo shares the control, never the filter state.
pub(super) fn apply(
    audio: &mut Audio,
    filter: Biquad,
    frames: usize,
    gates: &[u64],
    mask: u64,
    cancel: &dyn Fn() -> bool,
) -> Result<()> {
    let coefficient = |seconds: f64| 1. - (-1. / (seconds * audio.sample_rate as f64)).exp();
    let (attack, release) = (coefficient(ATTACK_SECONDS), coefficient(RELEASE_SECONDS));
    let mut state = [[0.; 2]; 2];
    let mut mix = 0.;
    for (index, chunk) in audio
        .samples
        .chunks_mut(frames * audio.channels)
        .enumerate()
    {
        ensure!(!cancel(), "Cancelled");
        let active = gates.get(index).is_some_and(|bits| bits & mask != 0);
        if !active && mix < 1e-5 {
            mix = 0.;
            state = [[0.; 2]; 2];
            continue;
        }
        let (target, speed) = if active { (1., attack) } else { (0., release) };
        for frame in chunk.chunks_exact_mut(audio.channels) {
            mix += speed * (target - mix);
            for (sample, z) in frame.iter_mut().zip(&mut state) {
                let dry = *sample as f64;
                let wet = filter.b[0] * dry + z[0];
                z[0] = filter.b[1] * dry - filter.a[1] * wet + z[1];
                z[1] = filter.b[2] * dry - filter.a[2] * wet;
                *sample = (dry + mix * (wet - dry)) as f32;
            }
        }
    }
    Ok(())
}
