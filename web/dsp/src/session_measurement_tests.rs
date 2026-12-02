use super::*;
use std::cell::Cell;

#[test]
fn master_reuses_matching_analysis_and_refuses_a_different_profile_or_input() {
    let pcm: Vec<_> = (0..12000).map(|i| 0.1 * (i as f32 * 0.08).sin()).collect();
    let new_session = || Session::new(pcm.clone(), 48_000, 1).unwrap();
    let session = new_session();
    let settings = master_settings("{}").unwrap();
    let neutral = profile("neutral").unwrap();
    let progress = Cell::new(false);
    let callback = |_, message: &str| {
        if message == "Reusing input analysis" {
            progress.set(true);
        }
    };
    let cold = session
        .master_source(&settings, &neutral, &callback)
        .unwrap();
    assert!(!progress.get());
    session.analyze("{}").unwrap();
    let warm = session
        .master_source(&settings, &neutral, &callback)
        .unwrap();
    assert!(progress.get());
    assert_eq!(warm.audio.samples, cold.audio.samples);
    assert_eq!(
        serde_json::to_value(warm.report.input).unwrap(),
        serde_json::to_value(cold.report.input).unwrap()
    );
    assert_eq!(
        serde_json::to_value(warm.report.output).unwrap(),
        serde_json::to_value(cold.report.output).unwrap()
    );

    let target = profile("metal").unwrap();
    progress.set(false);
    session
        .master_source(&settings, &target, &callback)
        .unwrap();
    assert!(!progress.get());
    progress.set(false);
    new_session()
        .master_source(&settings, &neutral, &callback)
        .unwrap();
    assert!(!progress.get());
}
