use super::*;
use crate::{
    audio, export,
    gui::{
        test_fixture,
        track_eq::TrackEq,
        worker::{Event, TrackResult},
    },
    preview, profiles,
};
use std::{
    fs,
    path::Path,
    sync::{atomic::AtomicBool, mpsc},
    time::Duration,
};

fn queue(dir: &Path) -> MasterCraftApp {
    let mut app = test_fixture::app(&egui::Context::default());
    app.add_paths(vec![
        "first/Mix.wav".into(),
        "second/Mix.wav".into(),
        "Other.wav".into(),
    ]);
    app.settings.out_dir = dir.to_owned();
    app.settings.safety = false;
    app.settings.dither = false;
    let profile = profiles::resolve("neutral", Path::new(".")).unwrap();
    let before = Arc::new(
        Audio::new(
            (0..24000)
                .flat_map(|i| {
                    let x = (i as f32 * 0.1).sin() * 0.08;
                    [x, -x]
                })
                .collect(),
            48000,
            2,
        )
        .unwrap(),
    );
    for i in 0..2 {
        let mut settings = app.settings.clone();
        settings.manual_eq[3].gain = if i == 0 { -3. } else { 2. };
        settings.set_invert_right(i == 1);
        settings.eq_hold_loudness = false;
        let track = &mut app.tracks[i];
        track.eq = TrackEq::capture(&settings);
        let master = preview::master(
            &before,
            &settings,
            &profile,
            None,
            &track.path.to_string_lossy(),
            &|_, _| {},
            &|| false,
        )
        .unwrap();
        track.result = Some(Arc::new(TrackResult {
            before: before.clone(),
            raw: Some(master.raw),
            raw_analysis: Some(master.raw_analysis),
            eq_parameters: Some(master.parameters),
            after: Some(master.audio),
            analysis: master.report.input.clone(),
            input_measurement: None,
            report: Some(master.report),
        }));
    }
    app.tracks[2].result = app.tracks[0].result.clone(); // flat draft, measured cut
    app.load_track_selection(Some(0));
    app.approve(0).unwrap();
    app.approve(1).unwrap();
    assert!(app.approve(2).is_err());
    app
}

fn run(app: &mut MasterCraftApp, stop_after_first: bool) {
    let jobs = app.reviewed_jobs();
    app.active_job = Some(JobKind::ReviewedExport);
    app.busy = true;
    app.cancel.store(false, Ordering::Relaxed);
    delivery::run(jobs, &app.cancel, |event| {
        if stop_after_first && matches!(event, Event::Reviewed(0, _)) {
            app.cancel.store(true, Ordering::Relaxed);
        }
        app.tx.send(event).unwrap();
    });
    app.poll();
    assert!(!app.busy);
}

#[test]
fn reviewed_eq_and_polarity_match_single_exports_even_after_cancel_and_name_collisions() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = queue(dir.path());
    let existing = dir.path().join("Mix_master.wav");
    fs::write(&existing, b"keep me").unwrap();
    app.select_track(Some(1));
    run(&mut app, true);
    assert!(
        app.status.contains("1 completed · 0 failed · 2 skipped"),
        "{}",
        app.status
    );
    assert!(dir.path().join("Mix_master_2.wav").is_file());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    run(&mut app, false);
    run(&mut app, false);
    assert!(
        app.status.contains("2 completed · 0 failed · 1 skipped"),
        "{}",
        app.status
    );
    assert_eq!(fs::read(&existing).unwrap(), b"keep me");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 5);
    for i in 0..2 {
        let track = &app.tracks[i];
        let mut settings = app.delivery_settings(i);
        assert_eq!(settings.invert_right(), i == 1);
        settings.out_dir = dir.path().join(format!("single{i}"));
        let (tx, rx) = mpsc::channel();
        eq_jobs::export_selected(
            i,
            track.path.clone(),
            track.result.clone().unwrap(),
            settings,
            tx,
            Arc::new(AtomicBool::new(false)),
            egui::Context::default(),
        );
        let single = loop {
            match rx.recv_timeout(Duration::from_secs(15)).unwrap() {
                Event::Ready(_, ready) => break ready,
                Event::Progress(..) => {}
                _ => panic!("Single export failed"),
            }
        };
        let report = single.report.as_ref().unwrap();
        let expected = audio::load(Path::new(report.exports[0]["path"].as_str().unwrap())).unwrap();
        let actual = audio::load(&dir.path().join(format!("Mix_master_{}.wav", i + 2))).unwrap();
        assert!(actual.same_pcm(&expected));
    }
}

#[test]
fn edits_revoke_approval_and_only_current_measured_audio_can_be_checked() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = queue(dir.path());
    app.settings.manual_eq[3].gain += 1.;
    assert_eq!(app.reviewed_jobs().len(), 1);
    assert!(app.approve(0).is_err());
    app.settings.manual_eq[3].gain -= 1.;
    assert_eq!(app.reviewed_jobs()[0].index, 1);
    app.approve(0).unwrap();
    app.settings.set_invert_right(true);
    assert!(app.approve(0).is_err());
    assert_eq!(app.reviewed_jobs().len(), 1);
    app.settings.set_invert_right(false);
    app.settings.modules["resonance"]["adaptive"] = true.into();
    assert!(app.reviewed_jobs().is_empty());
    assert!(app.approve(1).is_err());
    app.settings.modules = serde_json::json!({});
    app.approve(1).unwrap();
    app.settings.output_sr = 44100;
    assert!(app.reviewed_jobs().is_empty());
    app.approve(1).unwrap();
    let result = Arc::make_mut(app.tracks[1].result.as_mut().unwrap());
    result.after = Some(Arc::new(result.after.as_deref().unwrap().clone()));
    assert!(app.reviewed_jobs().is_empty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn retry_recovers_write_failure_and_resumes_after_one_format_was_persisted() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("out");
    fs::write(&folder, b"not a directory").unwrap();
    let mut app = queue(&folder);
    app.settings.formats.push("wav16".into());
    app.refresh_reviews();
    app.approve(0).unwrap();
    run(&mut app, false);
    assert!(
        app.status.contains("0 completed · 1 failed · 2 skipped"),
        "{}",
        app.status
    );
    fs::rename(&folder, dir.path().join("blocker")).unwrap();

    let job = app.reviewed_jobs().pop().unwrap();
    let first = folder.join("Mix_master.wav");
    let mut partial = job.outcome;
    let interrupted = export::export_into(
        job.result.after.as_ref().unwrap(),
        &job.file,
        &job.settings,
        &|| first.exists(),
        &mut partial.exports,
    );
    assert!(interrupted.is_err());
    assert_eq!(partial.exports.len(), 1);
    app.record_delivery(0, partial);
    run(&mut app, false);
    assert!(
        app.status.contains("1 completed · 0 failed"),
        "{}",
        app.status
    );
    let report = folder.join("Mix_master.report.json");
    let saved: crate::report::Report = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(saved.exports.len(), 2);
    fs::rename(&report, dir.path().join("moved.json")).unwrap();
    run(&mut app, false);
    assert!(report.is_file());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);

    let second = folder.join("Mix_master_16bit.wav");
    fs::rename(&second, dir.path().join("moved.wav")).unwrap();
    run(&mut app, false);
    assert!(second.is_file());
    assert!(!folder.join("Mix_master_2.wav").exists());
}
