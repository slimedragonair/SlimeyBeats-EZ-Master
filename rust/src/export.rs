use crate::{
    audio::{self, Audio, external_command},
    config::Settings,
    dsp::limiter,
    meters,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::{Builder, NamedTempFile};

fn wav(audio: &Audio, path: &Path, format: &str, dither: bool) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    crate::wav_encoding::write_wav(audio, file, format, dither)
}
fn temporary(dir: &Path, suffix: &str) -> Result<NamedTempFile> {
    Ok(Builder::new()
        .prefix(".mastercraft-")
        .suffix(suffix)
        .tempfile_in(dir)?)
}

pub fn resample(input: &Audio, rate: u32, dir: &Path) -> Result<Audio> {
    if rate == 0 || rate == input.sample_rate {
        return Ok(input.clone());
    }
    let source = temporary(dir, ".wav")?;
    wav(input, source.path(), "wav32f", false)?;
    let dest = temporary(dir, ".wav")?;
    let out = external_command("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(source.path())
        .args(["-ar", &rate.to_string(), "-c:a", "pcm_f32le", "-f", "wav"])
        .arg(dest.path())
        .output()
        .context("FFmpeg is required to change sample rate")?;
    ensure!(
        out.status.success(),
        "Resampling failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    audio::load(dest.path())
}

fn encode(audio: &Audio, path: &Path, format: &str, dither: bool, dir: &Path) -> Result<()> {
    if format.starts_with("wav") {
        return wav(audio, path, format, dither);
    }
    let source = temporary(dir, ".wav")?;
    let intermediary = if format == "mp3" {
        "wav32f"
    } else if format.ends_with("16") {
        "wav16"
    } else {
        "wav24"
    };
    wav(audio, source.path(), intermediary, dither)?;
    let mut cmd = external_command("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(source.path());
    if format == "mp3" {
        cmd.args(["-c:a", "libmp3lame", "-b:a", "320k", "-f", "mp3"]);
    } else {
        cmd.args(["-c:a", "flac", "-compression_level", "5", "-f", "flac"]);
    }
    let result = cmd
        .arg(path)
        .output()
        .context("FFmpeg is required for FLAC and MP3 exports")?;
    ensure!(
        result.status.success(),
        "Encoding failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}

pub(crate) fn output_name(input: &Path, suffix: &str, format: &str) -> (String, &'static str) {
    let name = input.file_stem().unwrap_or_default().to_string_lossy();
    let (tag, extension) = match format {
        "wav16" => ("_16bit", "wav"),
        "wav32f" => ("_32f", "wav"),
        "flac16" => ("_16bit", "flac"),
        "flac24" => ("", "flac"),
        "mp3" => ("", "mp3"),
        _ => ("", "wav"),
    };
    (format!("{name}{suffix}{tag}"), extension)
}

/// Persist without replacing an existing file, including simultaneous jobs with the same basename.
pub fn persist_unique(
    mut temp: NamedTempFile,
    dir: &Path,
    stem: &str,
    extension: &str,
) -> Result<PathBuf> {
    for index in 0..10000 {
        let suffix = if index == 0 {
            String::new()
        } else {
            format!("_{}", index + 1)
        };
        let path = dir.join(format!("{stem}{suffix}.{extension}"));
        match temp.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                temp = error.file
            }
            Err(error) => return Err(error.error.into()),
        }
    }
    bail!("Could not allocate a free output name after 10000 collisions")
}

pub fn export(
    audio: &Audio,
    input_path: &Path,
    s: &Settings,
    cancel: &dyn Fn() -> bool,
) -> Result<Vec<Value>> {
    let mut results = Vec::new();
    export_into(audio, input_path, s, cancel, &mut results)?;
    Ok(results)
}

/// Keep receipts for already persisted formats even if a later encode fails.
pub(crate) fn export_into(
    audio: &Audio,
    input_path: &Path,
    s: &Settings,
    cancel: &dyn Fn() -> bool,
    results: &mut Vec<Value>,
) -> Result<()> {
    std::fs::create_dir_all(&s.out_dir)
        .with_context(|| format!("Create {}", s.out_dir.display()))?;
    let working = prepare_delivery(audio, s)?;
    for format in &s.formats {
        ensure!(!cancel(), "Cancelled");
        let (base, ext) = output_name(input_path, &s.suffix, format);
        let temp = temporary(&s.out_dir, &format!(".{ext}"))?;
        // An encoding retry owns its attenuation. Other formats still start
        // from the same prepared PCM and borrow it on the first pass.
        let mut source = Cow::Borrowed(working.as_ref());
        let mut passes = 0;
        let metrics = loop {
            passes += 1;
            encode(&source, temp.path(), format, s.dither, &s.out_dir)?;
            let decoded = audio::load(temp.path())?;
            let measured = meters::measure(&decoded)?;
            if measured.true_peak_dbtp <= s.ceiling_dbtp + 0.005 {
                break measured;
            }
            ensure!(
                passes < 5,
                "Decoded export still exceeds the ceiling after {passes} encodes"
            );
            source
                .to_mut()
                .gain(s.ceiling_dbtp - 0.15 - measured.true_peak_dbtp);
            ensure!(!cancel(), "Cancelled");
        };
        ensure!(!cancel(), "Cancelled");
        temp.as_file().sync_all()?;
        let path = persist_unique(temp, &s.out_dir, &base, ext)?;
        results.push(json!({"path":path,"format":format,"sample_rate":source.sample_rate,"encode_passes":passes,
            "decoded_metrics":metrics,"dither":s.dither&&format!="wav32f"&&format!="mp3"}));
    }
    Ok(())
}

fn prepare_delivery<'a>(audio: &'a Audio, settings: &Settings) -> Result<Cow<'a, Audio>> {
    let mut working = if settings.output_sr == 0 || settings.output_sr == audio.sample_rate {
        Cow::Borrowed(audio)
    } else {
        Cow::Owned(resample(audio, settings.output_sr, &settings.out_dir)?)
    };
    let trim = limiter::guard_trim(meters::true_peak_dbtp(&working)?, settings.ceiling_dbtp);
    if trim < 0. {
        working.to_mut().gain(trim);
    }
    Ok(working)
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;

pub fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut temp = temporary(dir, ".json")?;
    serde_json::to_writer_pretty(&mut temp, value)?;
    temp.write_all(b"\n")?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)
        .map_err(|e| e.error)
        .with_context(|| {
            format!(
                "Cannot create {} (existing files are preserved)",
                path.display()
            )
        })?;
    Ok(())
}
