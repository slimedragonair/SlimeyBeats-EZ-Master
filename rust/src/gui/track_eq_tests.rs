use crate::config::Settings;
use crate::gui::{
    app::TrackScope, recovery_capture::capture, recovery_key, recovery_restore, test_fixture,
};
use eframe::egui;

#[test]
fn selected_processing_and_queue_take_the_correct_drafts() {
    let ctx = egui::Context::default();
    let mut app = test_fixture::app(&ctx);
    app.add_paths(vec!["A.wav".into(), "B.wav".into()]);
    app.settings.manual_eq[0].gain = -4.;
    app.settings.eq_output_db = -1.;
    app.settings.eq_hold_loudness = false;
    app.settings.intensity = 0.7;
    app.settings.set_invert_right(true);
    app.suggested_eq = Some(app.settings.manual_eq.clone());
    app.loaded = Some(0);
    app.select_track(Some(1));
    assert_eq!(app.settings.manual_eq, Settings::default().manual_eq);
    assert_eq!(app.settings.eq_output_db, 0.);
    assert!(app.settings.eq_hold_loudness && app.suggested_eq.is_none());
    assert_eq!(app.loaded, None);
    assert_eq!(app.settings.intensity, 0.7);

    app.settings.manual_eq[1].gain = 2.;
    let selected = app.batch_inputs(TrackScope::Selected);
    assert_eq!(
        selected.iter().map(|item| item.index).collect::<Vec<_>>(),
        [1]
    );
    let queue = app.batch_inputs(TrackScope::Queue);
    assert_eq!(
        queue.iter().map(|item| item.index).collect::<Vec<_>>(),
        [0, 1]
    );
    let [mut first, mut second] = [app.settings.clone(), app.settings.clone()];
    queue[0].eq.apply(&mut first);
    queue[1].eq.apply(&mut second);
    assert_eq!((first.manual_eq[0].gain, first.eq_output_db), (-4., -1.));
    assert!(!first.eq_hold_loudness);
    assert!(first.invert_right());
    assert!(!second.invert_right());
    assert_eq!(
        (second.manual_eq[0].gain, second.manual_eq[1].gain),
        (0., 2.)
    );
    app.select_track(Some(0));
    assert_eq!(app.settings.manual_eq, first.manual_eq);
    super::TrackEq::default().apply_eq(&mut app.settings);
    assert!(app.settings.invert_right());

    app.busy = true;
    app.select_track(Some(1));
    assert_eq!(app.selected, Some(0));
}

#[test]
fn recovery_fingerprints_and_restores_nonselected_drafts() {
    let ctx = egui::Context::default();
    let mut app = test_fixture::app(&ctx);
    app.add_paths(vec!["A.wav".into(), "B.wav".into()]);
    let baseline = recovery_key::key(&app).unwrap();
    app.select_track(Some(1));
    app.settings.manual_eq[5].gain = -2.75;
    app.settings.set_invert_right(true);
    app.select_track(Some(0));
    assert_ne!(baseline, recovery_key::key(&app).unwrap());
    let saved = capture(&app).unwrap();
    let mut restored = test_fixture::app(&ctx);
    recovery_restore::prepare(saved.payload, saved.audio)
        .unwrap()
        .adopt(&mut restored);
    assert_eq!(restored.selected, Some(0));
    assert!(!restored.settings.invert_right());
    restored.select_track(Some(1));
    assert_eq!(restored.settings.manual_eq[5].gain, -2.75);
    assert!(restored.settings.invert_right());
}
