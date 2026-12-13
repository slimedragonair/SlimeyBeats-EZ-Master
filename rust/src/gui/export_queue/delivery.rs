//! One encoder at a time. A report failure must not turn saved audio into a pending encode.
use super::{Outcome, State};
use crate::config::Settings;
use crate::gui::{
    eq_jobs,
    worker::{Event, TrackResult, save_report},
};
use anyhow::{Context, Result, ensure};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
};

pub(super) struct Job {
    pub index: usize,
    pub file: PathBuf,
    pub result: Arc<TrackResult>,
    pub settings: Settings,
    pub outcome: Outcome,
}

pub(super) fn start(
    jobs: Vec<Job>,
    tx: Sender<Event>,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        run(jobs, &cancel, |event| {
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    });
}

pub(super) fn run(jobs: Vec<Job>, cancel: &Arc<AtomicBool>, send: impl Fn(Event)) {
    let total = jobs.len();
    for (ordinal, mut job) in jobs.into_iter().enumerate() {
        let index = job.index;
        let cancelled = || cancel.load(Ordering::Relaxed);
        if cancelled() {
            if !matches!(job.outcome.state, State::Completed) {
                job.outcome.state = State::Skipped;
            }
        } else {
            let progress = |fraction: f32, message: &str| {
                send(Event::Progress(
                    index,
                    (ordinal as f32 + fraction) / total as f32,
                    format!("{} / {total} · {message}", ordinal + 1),
                ));
            };
            progress(0., "Exporting reviewed master");
            job.outcome.state = match deliver(&mut job, cancel, &progress) {
                Ok(()) => State::Completed,
                Err(_) if cancelled() => State::Skipped,
                Err(error) => State::Failed(format!("{error:#}")),
            };
        }
        send(Event::Reviewed(index, job.outcome));
    }
    send(Event::Finished);
}

fn still_saved(path: &Path) -> Result<bool> {
    match path.metadata() {
        Ok(info) => Ok(info.is_file() && info.len() > 0),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).with_context(|| format!("Check {}", path.display())),
    }
}

fn deliver(job: &mut Job, cancel: &Arc<AtomicBool>, progress: &dyn Fn(f32, &str)) -> Result<()> {
    let outcome = &mut job.outcome;
    let mut missing = job.settings.clone();
    // Only our own receipts count. An unrelated file of the expected name is a collision.
    for export in &outcome.exports {
        let path = Path::new(export["path"].as_str().context("Missing output path")?);
        if still_saved(path)? {
            missing
                .formats
                .retain(|format| export["format"] != format.as_str());
        }
    }
    if !missing.formats.is_empty() {
        outcome.report = None;
        outcome
            .exports
            .retain(|item| !missing.formats.iter().any(|f| item["format"] == f.as_str()));
        let audio = job
            .result
            .after
            .as_ref()
            .context("Missing reviewed preview")?;
        eq_jobs::export_prepared(
            audio,
            &job.file,
            &missing,
            cancel,
            progress,
            &mut outcome.exports,
        )?;
    } else if let Some(path) = &outcome.report
        && still_saved(path)?
    {
        return Ok(());
    }

    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
    let mut report = job.result.report.clone().context("Missing master report")?;
    // A retry can fill a gap before a surviving format. Keep the original user order.
    outcome.exports.sort_by_key(|item| {
        job.settings
            .formats
            .iter()
            .position(|f| item["format"] == f.as_str())
    });
    report.exports.clone_from(&outcome.exports);
    let settings = serde_json::to_value(&job.settings)?;
    for field in ["formats", "output_sr", "out_dir", "suffix", "dither"] {
        report.configuration[field] = settings[field].clone();
    }
    outcome.report = Some(save_report(&report).context("Audio saved · report failed")?);
    Ok(())
}
