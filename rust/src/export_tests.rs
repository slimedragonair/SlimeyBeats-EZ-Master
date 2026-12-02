use super::*;

#[test]
fn delivery_borrows_safe_pcm_and_only_copies_to_apply_an_actual_trim() {
    let mut input = Audio::new(vec![0.1, -0.15, 0.02, -0.1], 48_000, 1).unwrap();
    let settings = Settings::default();
    let working = prepare_delivery(&input, &settings).unwrap();
    assert!(matches!(working, Cow::Borrowed(x) if std::ptr::eq(x, &input)));

    input.samples[3] = 1.2;
    let before = input.samples.clone();
    let mut full_meter = input.clone();
    assert!(limiter::guard(&mut full_meter, settings.ceiling_dbtp).unwrap() < 0.);
    let working = prepare_delivery(&input, &settings).unwrap();
    assert!(matches!(working, Cow::Owned(_)));
    assert_eq!(input.samples, before);
    assert_eq!(working.samples, full_meter.samples);
}
