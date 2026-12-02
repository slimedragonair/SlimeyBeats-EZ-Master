//! Private real-mix timing and comparison probe. Never writes beside the inputs.
use anyhow::{Context, Result, ensure};
use mastercraft::{
    analysis,
    audio::{self, Audio},
    config::Settings,
    dsp::{eq_suggestion, manual_eq},
    export, meters, preview, profiles,
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

fn timed<T>(run: impl FnOnce() -> Result<T>) -> Result<(T, f64)> {
    let start = Instant::now();
    Ok((run()?, start.elapsed().as_secs_f64()))
}

fn audition_clip(audio: &Audio) -> Result<Audio> {
    let frames = audio.frames().min(audio.sample_rate as usize * 12);
    let first = (audio.frames() - frames) / 2;
    let mut samples =
        audio.samples[first * audio.channels..(first + frames) * audio.channels].to_vec();
    let fade = (audio.sample_rate as usize / 80).min(frames / 2).max(1);
    for (index, frame) in samples.chunks_exact_mut(audio.channels).enumerate() {
        let scale = index.min(frames - 1 - index).min(fade) as f32 / fade as f32;
        frame.iter_mut().for_each(|sample| *sample *= scale);
    }
    Audio::new(samples, audio.sample_rate, audio.channels)
}

fn save_clip(audio: &Audio, path: &Path) -> Result<()> {
    let mut output = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: audio.channels as u16,
            sample_rate: audio.sample_rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )?;
    for sample in &audio.samples {
        output.write_sample(*sample)?;
    }
    Ok(output.finalize()?)
}

fn compare(
    work: &Path,
    raw: &Audio,
    raw_analysis: &analysis::Analysis,
    profile: &Value,
) -> Result<Value> {
    let proposal = eq_suggestion::proposal(raw_analysis, profile)?;
    let settings = Settings {
        manual_eq: proposal.bands.clone(),
        ..Default::default()
    };
    let (after, eq_render_s) = timed(|| manual_eq::render(raw, &settings, &|| false))?;
    ensure!(
        raw.frames() == after.audio.frames(),
        "Suggested EQ changed the track length"
    );
    let [mut a, mut b] = [audition_clip(raw)?, audition_clip(&after.audio)?];
    let before = [meters::measure(&a)?, meters::measure(&b)?];
    let target = before[0]
        .integrated_lufs
        .min(before[1].integrated_lufs)
        .min(-18.);
    a.gain(target - before[0].integrated_lufs);
    b.gain(target - before[1].integrated_lufs);
    let [a_meter, b_meter] = [meters::measure(&a)?, meters::measure(&b)?];
    ensure!(
        (a_meter.integrated_lufs - b_meter.integrated_lufs).abs() <= 0.1,
        "Matched clips differ by more than 0.1 LU"
    );
    ensure!(
        a_meter.true_peak_dbtp.max(b_meter.true_peak_dbtp) <= -1.,
        "Matched clips have insufficient true-peak headroom"
    );
    save_clip(&a, &work.join("A.wav"))?;
    save_clip(&b, &work.join("B.wav"))?;
    Ok(json!({
        "comparison": "A: automatic master. B: same master with suggested EQ.",
        "seconds": a.duration(),
        "first_source_frame": (raw.frames() - a.frames()) / 2,
        "a": a_meter, "b": b_meter,
        "pre_match_clip_lufs": before.map(|x| x.integrated_lufs),
        "proposal": proposal,
        "full_eq_render_s": eq_render_s,
        "resolved_hold_db": after.hold_gain_db,
        "peak_trim_db": after.trim_db,
        "hold_converged": after.converged,
    }))
}

fn bench(input: &Path, work: &Path, repeats: usize, profile: &Value) -> Result<Value> {
    std::fs::create_dir(work)?;
    let (audio, decode_s) = timed(|| audio::load(input))?;
    let mut rows = Vec::new();
    let mut comparison = None;
    for repeat in 0..repeats {
        let mut settings = Settings::default();
        let (_, analyze_s) = timed(|| analysis::analyze(&audio, profile))?;
        let (master, master_s) = timed(|| {
            preview::master(
                &audio,
                &settings,
                profile,
                None,
                "fixture.wav",
                &|_, _| {},
                &|| false,
            )
        })?;
        settings.out_dir = work.join(format!("run-{}", repeat + 1));
        let mut outputs = Vec::new();
        for format in ["wav24", "mp3"] {
            settings.formats = vec![format.into()];
            let (output, wall_s) = timed(|| {
                export::export(&master.audio, Path::new("fixture.wav"), &settings, &|| {
                    false
                })
            })?;
            outputs.push(json!({"format": format, "wall_s": wall_s, "delivery": output}));
        }
        rows.push(json!({
            "analyze_s": analyze_s, "master_preview_s": master_s, "export": outputs,
            "preview_lufs": master.report.output.metrics.integrated_lufs,
            "preview_dbtp": master.report.output.metrics.true_peak_dbtp,
            "shared_pre_eq_pcm": std::sync::Arc::ptr_eq(&master.raw, &master.audio)
        }));
        eprintln!("Finished {} repetition {}", work.display(), repeat + 1);
        if repeat + 1 == repeats {
            comparison = Some(compare(work, &master.raw, &master.raw_analysis, profile)?);
        }
    }
    Ok(json!({
        "seconds": audio.duration(), "frames": audio.frames(), "sample_rate": audio.sample_rate,
        "channels": audio.channels, "decode_s": decode_s, "runs": rows, "audition": comparison,
    }))
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().context("Expected a new output directory")?);
    let repeats = args
        .next()
        .context("Expected a repetition count")?
        .to_string_lossy()
        .parse::<usize>()?;
    ensure!((1..=5).contains(&repeats), "Use one to five repetitions");
    let inputs: Vec<PathBuf> = args.map(PathBuf::from).collect();
    ensure!(!inputs.is_empty(), "Supply one or more local audio files");
    let profile = profiles::resolve("neutral", Path::new("."))?;
    std::fs::create_dir(&root)?;
    for (index, input) in inputs.iter().enumerate() {
        let case = root.join(format!("mix-{:02}", index + 1));
        let result = bench(input, &case, repeats, &profile)?;
        export::write_json(&case.join("report.json"), &result)?;
    }
    Ok(())
}
