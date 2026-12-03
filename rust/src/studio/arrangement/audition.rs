//! Bounded, listening-only comparison of two rendered versions at the same song time.
use super::{
    Arrangement, ArrangementPlayer, AssetLibrary, AssetValidationCache, FrameRange, RenderOptions,
};
use crate::{audio::Audio, meters::lin};
use anyhow::{Context, Result, ensure};
use ebur128::{EbuR128, Mode};
use serde::Serialize;

pub const MAX_MATCH_SECONDS: u64 = 30;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct AuditionMatch {
    pub before_lufs: f64,
    pub after_lufs: f64,
    pub before_gain: f64,
    pub after_gain: f64,
    pub range: FrameRange,
}

pub fn match_range(
    rate: u32,
    shared_frames: u64,
    selection: Option<FrameRange>,
) -> Result<FrameRange> {
    ensure!(rate > 0, "Comparison sample rate is unavailable.");
    let selected = selection.unwrap_or(FrameRange {
        start_frame: 0,
        end_frame: shared_frames,
    });
    ensure!(
        selected.start_frame < selected.end_frame && selected.end_frame <= shared_frames,
        "Choose a range present in both A and B."
    );
    let end_frame = selected.end_frame.min(
        selected
            .start_frame
            .saturating_add(u64::from(rate) * MAX_MATCH_SECONDS),
    );
    ensure!(
        end_frame - selected.start_frame >= u64::from(rate) * 2 / 5,
        "Loudness matching needs at least 0.4 seconds shared by A and B."
    );
    Ok(FrameRange {
        start_frame: selected.start_frame,
        end_frame,
    })
}

pub fn rendered_loudness(
    document: &Arrangement,
    assets: &AssetLibrary,
    options: &RenderOptions,
    range: FrameRange,
    cancel: &dyn Fn() -> bool,
) -> Result<f64> {
    let mut player = ArrangementPlayer::prepare_bounded(
        document,
        assets,
        options,
        &mut AssetValidationCache::default(),
        range.start_frame,
        u64::from(document.sample_rate) * 3 / 2,
        cancel,
    )?;
    let channels = document.channels;
    let mut meter = EbuR128::new(channels as u32, document.sample_rate, Mode::I)?;
    let mut block = [0.0; 4096];
    while player.position() < range.end_frame {
        ensure!(!cancel(), "Cancelled");
        let frames = (range.end_frame - player.position()).min(2048) as usize;
        let samples = &mut block[..frames * channels];
        ensure!(
            player.process_block(samples)? == frames,
            "Comparison ended before the selected range."
        );
        meter.add_frames_f32(samples)?;
    }
    audible(meter.loudness_global()?)
}

pub fn reference_loudness(audio: &Audio, range: FrameRange) -> Result<f64> {
    ensure!(
        range.start_frame < range.end_frame && range.end_frame <= audio.frames() as u64,
        "Reference does not cover the selected range."
    );
    let mut meter = EbuR128::new(audio.channels as u32, audio.sample_rate, Mode::I)?;
    let samples = audio
        .samples
        .get(range.start_frame as usize * audio.channels..range.end_frame as usize * audio.channels)
        .context("Reference does not cover the selected range.")?;
    meter.add_frames_f32(samples)?;
    audible(meter.loudness_global()?)
}

fn audible(value: f64) -> Result<f64> {
    ensure!(
        value.is_finite() && value > -70.0,
        "This range is too quiet to match. Choose an audible section in both A and B."
    );
    Ok(value)
}

impl AuditionMatch {
    pub fn new(before_lufs: f64, after_lufs: f64, range: FrameRange) -> Self {
        let target = before_lufs.min(after_lufs);
        Self {
            before_lufs,
            after_lufs,
            before_gain: lin(target - before_lufs),
            after_gain: lin(target - after_lufs),
            range,
        }
    }
}
