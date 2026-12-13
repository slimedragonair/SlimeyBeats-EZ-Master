//! The stage survives native EQ's configuration replacement. Keep the effective
//! target in Report::target_lufs and the actual readings in their existing fields.
use crate::config::Settings;
use serde_json::{Value, json};

pub(super) fn detail(
    requested: f64,
    reference: Option<f64>,
    gain_limited: bool,
    settings: &Settings,
) -> Value {
    json!({
        "requested_lufs": requested,
        "reference_lufs": reference,
        "gain_limited": gain_limited,
        "max_makeup_db": settings.max_makeup_db,
    })
}
