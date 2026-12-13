use super::track_eq::TrackEq;
use crate::{
    analysis::{self, Analysis, MeasuredInput},
    audio::{self, Audio},
    config::Settings,
    export, preview, profiles,
    report::Report,
};
use anyhow::{Result, ensure};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
};

#[derive(Clone)]
pub struct TrackResult {
    pub before: Arc<Audio>,
    pub raw: Option<Arc<Audio>>,
    pub raw_analysis: Option<Arc<Analysis>>,
    pub eq_parameters: Option<crate::dsp::eq_chain::EqParameters>,
    pub after: Option<Arc<Audio>>,
    pub analysis: Analysis,
    pub(super) input_measurement: Option<Arc<MeasuredInput>>,
    pub report: Option<Report>,
}
pub struct SuggestedEq {
    pub source: Arc<Audio>,
    pub profile: String,
    pub mode: String,
    pub no_change: bool,
    pub bands: Vec<crate::config::EqBand>,
    pub note: String,
}
pub enum Event {
    Suggestion(usize, SuggestedEq),
    SuggestionUnavailable(String),
    Progress(usize, f32, String),
    Ready(usize, Arc<TrackResult>),
    Reviewed(usize, super::export_queue::Outcome),
    Failed(usize, String),
    Finished,
    EqRendered(usize, u64, Arc<TrackResult>),
    EqRenderFailed(usize, u64, String),
}

pub fn suggest_eq(
    index: usize,
    result: Arc<TrackResult>,
    settings: Settings,
    tx: Sender<Event>,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let work = (|| -> Result<_> {
            ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
            let p = profiles::resolve(
                &settings.profile,
                &crate::paths::app_root().join("profiles"),
            )?;
            let source = result.raw.as_ref().unwrap_or(&result.before).clone();
            let fallback;
            let measured = if result.raw.is_none() {
                &result.analysis
            } else if let Some(measurement) = result.raw_analysis.as_deref() {
                measurement
            } else {
                // A raw master without its measurement cannot use the original's analysis.
                fallback = analysis::analyze(&source, &p)?;
                &fallback
            };
            let proposal =
                crate::dsp::eq_suggestion::mastering_proposal(measured, &p, &settings.mode)?;
            let summary = match &proposal.high_frequency {
                _ if proposal.no_change => {
                    "No change recommended. Your current EQ was kept.".into()
                }
                Some(highs) if highs.excess_candidate => format!(
                    "Possible excess at {:.0}–{:.1} kHz. Proposed Air cut: {:.2} dB. Heuristic; compare by ear.",
                    highs.band_low_hz / 1000.,
                    highs.band_high_hz / 1000.,
                    proposal.bands[6].gain
                ),
                Some(_) => "Gentle tone proposal; no extra upper-treble cut was identified.".into(),
                None => "Gentle tone proposal; the extra upper-treble check is unavailable.".into(),
            };
            ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
            Ok(SuggestedEq {
                source,
                profile: settings.profile.clone(),
                mode: settings.mode.clone(),
                no_change: proposal.no_change,
                bands: proposal.bands,
                note: format!(
                    "{summary}\nProposed from {} · {} starting point. {}",
                    if result.raw.is_some() {
                        "automatic master"
                    } else {
                        "original"
                    },
                    p["display_name"].as_str().unwrap_or("Custom"),
                    proposal.notes.join(" ")
                ),
            })
        })();
        let event = match work {
            Ok(proposal) => Event::Suggestion(index, proposal),
            Err(e) => Event::SuggestionUnavailable(format!("{e:#}")),
        };
        let _ = tx.send(event);
        let _ = tx.send(Event::Finished);
        ctx.request_repaint();
    });
}
pub struct BatchInput {
    pub index: usize,
    pub path: PathBuf,
    pub audio: Option<Arc<Audio>>,
    pub(super) previous: Option<Arc<TrackResult>>,
    pub(super) eq: TrackEq,
}

pub fn batch(
    files: Vec<BatchInput>,
    settings: Settings,
    analyze_only: bool,
    tx: Sender<Event>,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
    root: PathBuf,
) {
    std::thread::spawn(move || {
        let first = files.first().map(|input| input.index).unwrap_or(0);
        if let Err(error) = super::tool_setup::for_inputs(
            files
                .iter()
                .filter(|input| input.audio.is_none())
                .map(|input| input.path.as_path())
                .chain(settings.reference.as_deref()),
            cancel.clone(),
            &|fraction, message| {
                let _ = tx.send(Event::Progress(first, fraction, message.into()));
                ctx.request_repaint();
            },
        ) {
            for input in &files {
                let _ = tx.send(Event::Failed(
                    input.index,
                    format!("Codec preparation: {error:#}"),
                ));
            }
            let _ = tx.send(Event::Finished);
            ctx.request_repaint();
            return;
        }
        let profile = profiles::resolve(&settings.profile, &root.join("profiles"));
        let reference: Result<_> = profile
            .as_ref()
            .map_err(|e| anyhow::anyhow!("{e:#}"))
            .and_then(|p| {
                settings
                    .reference
                    .as_ref()
                    .map(|f| analysis::analyze(&audio::load(f)?, p))
                    .transpose()
            });
        let total = files.len().max(1) as f32;
        for (
            ordinal,
            BatchInput {
                index,
                path: file,
                audio: recovered,
                previous,
                eq,
            },
        ) in files.into_iter().enumerate()
        {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let result = (|| -> Result<TrackResult> {
                let p = profile.as_ref().map_err(|e| anyhow::anyhow!("{e:#}"))?;
                let r = reference
                    .as_ref()
                    .map_err(|e| anyhow::anyhow!("Reference: {e:#}"))?;
                let mut before = match recovered {
                    Some(audio) => audio,
                    None => Arc::new(audio::load(&file)?),
                };
                // Reopen first so replacing the file in place cannot reuse a
                // stale analysis. Keep one immutable allocation on a match.
                if let Some(previous) = &previous
                    && previous.before.same_pcm(&before)
                {
                    before = previous.before.clone();
                }
                if analyze_only {
                    let measured = Arc::new(MeasuredInput::measure(before.clone(), p)?);
                    return Ok(TrackResult {
                        analysis: measured.analysis().clone(),
                        input_measurement: Some(measured),
                        before,
                        raw: None,
                        raw_analysis: None,
                        eq_parameters: None,
                        after: None,
                        report: None,
                    });
                }
                let progress = |fraction: f32, msg: &str| {
                    let overall = (ordinal as f32 + fraction.clamp(0., 1.)) / total;
                    let _ = tx.send(Event::Progress(index, overall, msg.into()));
                    ctx.request_repaint();
                };
                let mut track_settings = settings.clone();
                eq.apply(&mut track_settings);
                let measurement = previous
                    .as_ref()
                    .and_then(|previous| previous.input_measurement.as_ref())
                    .filter(|measurement| measurement.matches(&before, p))
                    .cloned();
                let name = file.to_string_lossy();
                let cancelled = || cancel.load(Ordering::Relaxed);
                let mut mastered = if let Some(measured) = &measurement {
                    preview::master_analyzed(
                        measured,
                        &track_settings,
                        r.as_ref(),
                        &name,
                        &progress,
                        &cancelled,
                    )?
                } else {
                    preview::master(
                        &before,
                        &track_settings,
                        p,
                        r.as_ref(),
                        &name,
                        &progress,
                        &cancelled,
                    )?
                };
                mastered.report.notes.push("Preview is in memory. Tweak or re-master, then use Export selected master to save it.".into());
                Ok(TrackResult {
                    analysis: mastered.report.input.clone(),
                    input_measurement: measurement,
                    before,
                    raw: Some(mastered.raw),
                    raw_analysis: Some(mastered.raw_analysis),
                    eq_parameters: Some(mastered.parameters),
                    after: Some(mastered.audio),
                    report: Some(mastered.report),
                })
            })();
            let event = match result {
                Ok(value) => Event::Ready(index, Arc::new(value)),
                Err(e) => Event::Failed(index, format!("{e:#}")),
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        }
        let _ = tx.send(Event::Finished);
        ctx.request_repaint();
    });
}

pub(super) fn save_report(report: &Report) -> Result<PathBuf> {
    if let Some(first) = report.exports.first().and_then(|e| e["path"].as_str()) {
        let path = Path::new(first);
        let dir = path.parent().unwrap();
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut temp, report)?;
        temp.as_file().sync_all()?;
        return export::persist_unique(
            temp,
            dir,
            &format!("{}.report", path.file_stem().unwrap().to_string_lossy()),
            "json",
        );
    }
    anyhow::bail!("Cannot save a report without an exported file")
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
