use crate::{analysis::Analysis, config::EqBand, profiles::BANDS};

pub(super) const GENTLE_LIMIT_DB: f64 = 1.5;
const MIN_PEAK_DB: f64 = 3.;
const MIN_PROFILE_EXCESS_DB: f64 = 4.;

pub(super) fn measured_peak(
    band: &EqBand,
    measurement: &Analysis,
    target: &[f64],
    offset: f64,
) -> Option<(f64, f64)> {
    if band.kind != "bell" {
        return None;
    }
    // Confirm the peak using measured octave values. Interpolating a slider's
    // center and flanks can blur a peak into one of its own neighboring values.
    let distance = |freq: f64| (freq / band.freq).log2().abs();
    let index =
        (0..BANDS.len()).min_by(|&a, &b| distance(BANDS[a]).total_cmp(&distance(BANDS[b])))?;
    let low = index.checked_sub(1)?;
    let high = index + 1;
    if high == BANDS.len() || ![low, index, high].into_iter().all(|i| measurement.valid[i]) {
        return None;
    }
    let peak = measurement.measured_db[index];
    let low = measurement.measured_db[low];
    let high = measurement.measured_db[high];
    let residual = peak - target[index] - offset;
    (residual >= MIN_PROFILE_EXCESS_DB && peak - low.max(high) >= MIN_PEAK_DB).then(|| {
        (
            residual.clamp(-8., 8.),
            (peak - (low + high) * 0.5).clamp(-6., 6.),
        )
    })
}

pub(super) fn cap_gentle(bands: &mut [EqBand]) {
    // Mastering only proposes bell cuts and a monotonic Air shelf (default Q
    // below 1/sqrt(2)). Each is bounded by its gain, so the sum of absolute
    // gains protects the entire cascade, including between sampled frequencies.
    let total: f64 = bands
        .iter()
        .filter(|band| band.on)
        .map(|band| band.gain.abs())
        .sum();
    if total > GENTLE_LIMIT_DB {
        let scale = (GENTLE_LIMIT_DB - 1e-9) / total;
        for band in bands.iter_mut().filter(|band| band.on) {
            band.gain *= scale;
        }
    }
}
