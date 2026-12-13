//! Optional time-selective resonance correction, after static EQ and before dynamics.
mod detector;
mod envelope;
#[cfg(test)]
mod tests;

use super::{planning, tonal_correction};
use crate::{
    audio::Audio,
    config::{EqBand, Settings},
    dsp::biquad,
};
use anyhow::Result;
use serde_json::{Value, json};

const Q: f64 = 7.;
const MIN_SPACING: f64 = 1.18;
const PERSISTENT_MAX_DB: f64 = 1.;
const INTERMITTENT_MAX_DB: f64 = 2.5;
const MIN_CUT_DB: f64 = 0.05;
const GRID_PER_OCTAVE: i32 = 384;

// The general planner's 24 points can miss the bottom of a narrow bell.
pub(super) fn remaining_cut(filters: &[EqBand], rate: u32, lo: f64, hi: f64, total: f64) -> f64 {
    let remaining = |l, h| tonal_correction::remaining_cut(filters, rate, l, h, total);
    filters
        .iter()
        .filter(|b| b.q == Q && (lo..=hi).contains(&b.freq))
        .map(|b| remaining((b.freq / 1.04).max(lo), (b.freq * 1.04).min(hi)))
        .fold(remaining(lo, hi), f64::min)
}

// The skirts of separated bells still add. Check full wet response across the
// search range and both shoulders before any samples are changed.
fn fit_budget(prior: &[EqBand], bells: &mut [EqBand], rate: u32, total: f64) {
    if bells.is_empty() {
        return;
    }
    let grid: Vec<_> = (-GRID_PER_OCTAVE / 2..=GRID_PER_OCTAVE * 5 / 2)
        .map(|step| 2000. * 2_f64.powf(step as f64 / GRID_PER_OCTAVE as f64))
        .take_while(|&hz| hz < 0.49 * rate as f64)
        .map(|hz| {
            (
                hz,
                (total + tonal_correction::response(prior, rate, hz)).clamp(0., total),
            )
        })
        .collect();
    for _ in 0..4 {
        let mut scale = 1_f64;
        for &(hz, room) in &grid {
            let cut = -tonal_correction::response(bells, rate, hz);
            if cut > room + 1e-5 {
                scale = scale.min(room / cut);
            }
        }
        if scale >= 1. {
            break;
        }
        for bell in &mut *bells {
            bell.gain *= 0.999 * scale;
        }
    }
}

pub(super) fn apply(
    audio: &mut Audio,
    settings: &Settings,
    intensity: f64,
    filters: &mut Vec<EqBand>,
    cancel: &dyn Fn() -> bool,
) -> Result<Value> {
    let limit = settings
        .number("resonance", "max_notches", 4.)
        .clamp(0., 16.) as usize;
    let max_db = settings.number("resonance", "max_db", INTERMITTENT_MAX_DB);
    let budget = planning::cut_budget(settings, intensity);
    let mut log = Vec::new();
    let mut peak_seconds = None;
    let mut strongest = 0.;
    if limit > 0 && max_db > 0. && budget > 0. {
        let scan = detector::scan(audio, cancel)?;
        let mut selected = Vec::new();
        let mut bells = Vec::<EqBand>::new();
        for peak in scan.peaks {
            let freq = peak.freq;
            if bells
                .iter()
                .any(|b| b.freq.max(freq) < MIN_SPACING * b.freq.min(freq))
            {
                continue;
            }
            let fraction = peak.active as f64 / scan.gates.len() as f64;
            // Even a high duty cycle can conceal an untroubled bridge or outro.
            let persistent = fraction >= 0.9
                && !scan
                    .gates
                    .windows(4)
                    .any(|run| run.iter().all(|bits| bits & peak.mask == 0));
            let cap = if persistent {
                PERSISTENT_MAX_DB
            } else {
                INTERMITTENT_MAX_DB
            };
            let room = tonal_correction::remaining_cut(
                filters,
                audio.sample_rate,
                freq / MIN_SPACING,
                freq * MIN_SPACING,
                budget,
            );
            let strength = ((peak.prominence_db - detector::MIN_PROMINENCE_DB) / 6.).clamp(0., 1.);
            let cut = (cap.min(max_db) * intensity * strength).min(room);
            if cut < MIN_CUT_DB {
                continue;
            }
            let band = EqBand {
                kind: "bell".into(),
                freq,
                gain: -cut,
                q: Q,
                on: true,
            };
            selected.push((peak, fraction, persistent));
            bells.push(band);
            if selected.len() == limit {
                break;
            }
        }
        fit_budget(filters, &mut bells, audio.sample_rate, budget);
        for (band, (peak, fraction, persistent)) in bells.into_iter().zip(selected) {
            if band.gain > -MIN_CUT_DB {
                continue;
            }
            let filter = biquad::from_band(&band, audio.sample_rate);
            if persistent {
                filter.apply(audio);
            } else {
                envelope::apply(audio, filter, scan.frames, &scan.gates, peak.mask, cancel)?;
            }
            let affected = peak.power * (1. - crate::meters::lin(band.gain)).powi(2);
            if affected > strongest {
                strongest = affected;
                peak_seconds = Some(peak.seconds);
            }
            let mut detail = json!(band);
            detail["mode"] = json!(if persistent {
                "persistent"
            } else {
                "intermittent"
            });
            detail["active_fraction"] = json!(fraction);
            detail["prominence_db"] = json!(peak.prominence_db);
            detail["peak_seconds"] = json!(peak.seconds);
            log.push(detail);
            // Broad dynamic EQ reserves the full wet response of the bells we actually ran.
            filters.push(band);
        }
    }
    Ok(json!({"adaptive":true, "filters":log, "peak_seconds":peak_seconds}))
}
