//! Find audible mono cancellation without diagnosing wiring or changing audio.
use crate::{audio::Audio, meters::Metrics};

const WINDOW_MS: usize = 500;
const MINIMUM_MS: usize = 100;
const WARNING_RATIO: f64 = 0.16; // ~8 dB lost vs mean stereo channel power.
const FLOOR_POWER: f64 = 1e-8;

pub(super) fn advice(audio: &Audio, metrics: &Metrics) -> (f64, String) {
    let mut detail = format!("Stereo correlation {:+.2}", metrics.correlation);
    if audio.channels != 2 {
        return (0., detail);
    }
    let rate = audio.sample_rate as usize;
    let window = rate * WINDOW_MS / 1000;
    let floor = FLOOR_POWER.max(10f64.powf(metrics.rms_dbfs / 10.) * 0.001);
    let mut worst = None;
    let mut flagged = 0;
    for (i, block) in audio.samples.chunks(window * 2).enumerate() {
        let n = block.len() / 2;
        if n < rate * MINIMUM_MS / 1000 {
            continue;
        }
        // Remove channel DC from this window before testing cancellation.
        let (mut l, mut r, mut energy, mut sum_power) = (0., 0., 0., 0.);
        for &[left, right] in block.as_chunks::<2>().0 {
            let (a, b) = (left as f64, right as f64);
            l += a;
            r += b;
            energy += a * a + b * b;
            sum_power += (a + b).powi(2);
        }
        energy -= (l * l + r * r) / n as f64;
        if energy <= 2. * n as f64 * floor {
            continue;
        }
        let ratio = ((sum_power - (l + r).powi(2) / n as f64) / (2. * energy)).max(0.);
        if ratio < WARNING_RATIO {
            flagged += n;
            if worst.is_none_or(|(_, best)| ratio < best) {
                worst = Some((i * window, ratio));
            }
        }
    }
    if let Some((frame, _)) = worst {
        let seconds = frame as f64 / rate as f64;
        detail.push_str(&format!(
            ". Strong cancellation in mono near {}:{:04.1} ({:.1} s total). Check the center before changing polarity.",
            frame / rate / 60, seconds % 60., flagged as f64 / rate as f64
        ));
        return (70., detail);
    }
    (if metrics.correlation < 0. { 60. } else { 0. }, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_polarity_flags_only_the_active_reversed_section() {
        let samples = (0..48000 * 4)
            .flat_map(|n| {
                let x = if n % 2 == 0 { 0.12 } else { -0.12 };
                match n / 48000 {
                    1 => [x, -x],
                    2 => [0.1, -0.1],
                    _ => [x, x],
                }
            })
            .collect();
        let audio = Audio::new(samples, 48000, 2).unwrap();
        let (severity, detail) = advice(&audio, &Metrics::default());
        assert_eq!(severity, 70.);
        assert!(detail.contains("0:01.0 (1.0 s total)"), "{detail}");
    }
}
