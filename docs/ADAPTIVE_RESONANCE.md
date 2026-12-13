# Adaptive resonance (opt-in)

Set `settings.modules.resonance.adaptive` to `true`. Missing or false retains
the original averaged-spectrum bells and report. For a bypass comparison, set
`modules.resonance.enabled` to `false`, render the same input and settings,
and match playback loudness before comparing the indicated passage. Turning
off adaptive alone selects legacy correction.

After corrective EQ, `engine/resonance/detector.rs` scans 2–8 kHz below 40%
of sample rate. It compares each band to both neighbors in consecutive Hann
windows. It requires 10 dB prominence, a minimum power and share of the mix,
and multiple confirmed windows. One 64-bit activity mask per window replaces
a stored spectrogram. Stereo power is combined without summing the waveforms.

`resonance/mod.rs` merges nearby candidates. Persistent peaks (at least 90%
confirmed, no four-window gap) get a gentle fixed bell. For intermittent
peaks, `envelope.rs` fades the bell in and out with linked 12 ms attack and
45 ms release. At unit intensity the caps are 1 and 2.5 dB respectively.
`max_db` can lower them; `max_notches` defaults to 4 (0–16). The planner
checks the combined wet response against `dynamic_eq.total_cut_max_db`
(default 3 dB) after static/reference EQ. It reserves the full bell depth
for broad dynamic EQ, so its cap can also change outside an event. This is
a sampled EQ budget, separate from de-essing and the final peak ceiling.

The `resonance` stage reports elapsed `seconds`. Adaptive `detail` includes
`adaptive: true`, `filters`, and `peak_seconds` (estimated strongest affected
window center in source seconds; null with no filters). Each bell retains
`type, freq, gain, q, on` and adds `mode` (persistent/intermittent),
`active_fraction` (confirmed share of all complete windows), `prominence_db`
and `peak_seconds` at its strongest confirmed window. Gain is the maximum
wet cut in signed dB, not continuous gain reduction.

Regression coverage: `rust/src/engine/resonance/tests.rs`. For a music check,
halve the first 20 seconds of `examples/audio/demo-input.wav`. On a copy, add
2,980/3,050/3,120/3,190 Hz sines (0.075 each, both channels, Hann envelope,
10–11 s). Compare adaptive to bypass on each file: measure 2,950–3,150 Hz
relative to 900–1,200 Hz (4,096-sample Welch) at 2–8 s and during the burst.
Aim for under 0.25 dB change before the event and a reduction during it.
Audition pitched leads, cymbals and sibilants before changing the default.
