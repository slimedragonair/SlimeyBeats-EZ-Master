//! Measure short, consecutive spectral peaks without retaining spectra or channel planes.
use crate::audio::Audio;
use anyhow::{Result, ensure};
use rustfft::{FftPlanner, num_complex::Complex32};
use std::f32::consts::TAU;

const STEPS_PER_OCTAVE: usize = 24;
const MIN_POWER: f64 = 1e-6; // -60 dBFS
const MIN_SHARE: f64 = 0.02;
pub(super) const MIN_PROMINENCE_DB: f64 = 10.;
const CONFIRM_WINDOWS: usize = 3;

#[derive(Default)]
pub(super) struct Peak {
    pub mask: u64,
    pub freq: f64,
    pub active: usize,
    pub power: f64,
    pub seconds: f64,
    pub prominence_db: f64,
    run: usize,
    energy: f64,
}

pub(super) struct Scan {
    pub frames: usize,
    pub peaks: Vec<Peak>,
    // One bit per candidate per window, about 1.3 MB/hour at 48 kHz.
    pub gates: Vec<u64>,
}

pub(super) fn scan(audio: &Audio, cancel: &dyn Fn() -> bool) -> Result<Scan> {
    let rate = audio.sample_rate as f64;
    let min_ratio = 10_f64.powf(MIN_PROMINENCE_DB / 10.);
    let frames = (audio.sample_rate as usize / 64).next_power_of_two();
    let mut peaks: Vec<_> = (0..=2 * STEPS_PER_OCTAVE)
        .map(|i| Peak {
            freq: 2000. * 2_f64.powf(i as f64 / STEPS_PER_OCTAVE as f64),
            mask: 1 << i,
            ..Default::default()
        })
        .take_while(|p| p.freq < 0.4 * rate)
        .collect();
    let window: Vec<_> = (0..frames)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / frames as f32).cos())
        .collect();
    let scale = 1. / (frames as f64 * frames as f64 * 0.375 * audio.channels as f64);
    let fft = FftPlanner::new().plan_fft_forward(frames);
    let mut bins = vec![Complex32::default(); frames];
    let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
    let mut sums = vec![0.; frames / 2 + 1];
    let mut gates = Vec::with_capacity(audio.frames() / frames);
    for (index, samples) in audio
        .samples
        .chunks_exact(frames * audio.channels)
        .enumerate()
    {
        ensure!(!cancel(), "Cancelled");
        // Pack L+iR: summing opposite bins cancels the cross term, even for antiphase.
        for ((bin, pair), &w) in bins
            .iter_mut()
            .zip(samples.chunks_exact(audio.channels))
            .zip(&window)
        {
            *bin = Complex32::new(pair[0] * w, pair.get(1).copied().unwrap_or(0.) * w);
        }
        fft.process_with_scratch(&mut bins, &mut scratch);
        for k in 1..=frames / 2 {
            sums[k] = sums[k - 1]
                + (bins[k].norm_sqr() as f64 + bins[frames - k].norm_sqr() as f64) * scale;
        }
        let floor = MIN_POWER.max(MIN_SHARE * sums[frames / 2]);
        let mut gate = 0;
        for p in &mut peaks {
            let center = (p.freq * frames as f64 / rate).round() as usize;
            let half = (center as f64 * 0.05).round() as usize;
            let offset = 2 * half + 2;
            let band = |k: usize| sums[k + half] - sums[k - half - 1];
            let power = band(center);
            let neighbor = band(center - offset).max(band(center + offset)).max(1e-12);
            if power < floor || power < min_ratio * neighbor {
                p.run = 0;
                continue;
            }
            p.run += 1;
            if p.run < CONFIRM_WINDOWS {
                continue;
            }
            gate |= p.mask;
            p.active += 1;
            p.energy += power;
            if power > p.power {
                p.power = power;
                p.prominence_db = 10. * (power / neighbor).log10();
                p.seconds = (index as f64 + 0.5) * frames as f64 / rate;
            }
        }
        gates.push(gate);
    }
    peaks.retain(|p| p.active >= 2);
    peaks.sort_by(|a, b| b.energy.total_cmp(&a.energy));
    Ok(Scan {
        frames,
        peaks,
        gates,
    })
}
