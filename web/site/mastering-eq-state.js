export function resetMasteringEq(settings, defaults) {
    settings.manual_eq = structuredClone(defaults.manual_eq);
    settings.eq_output_db = defaults.eq_output_db;
    settings.eq_hold_loudness = defaults.eq_hold_loudness;
}
