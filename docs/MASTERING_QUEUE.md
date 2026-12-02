# Mastering tracks and EQ

On desktop, add one or several independent mixes under **Mastering tracks**.
**Selected track** runs Analyze and Master for the highlighted mix. Switch
to **Whole queue** to run those actions in order on every queued mix. Export
still saves the selected preview when requested. Use Studio → Tracks when
several files should be edited and mixed into one song.

Each new mix starts with flat manual EQ, zero EQ output gain and default
loudness compensation. Returning to a desktop queue entry restores its own
accepted bands and level controls. Mastering direction, reference and delivery
choices stay shared. Local desktop recovery saves the EQ drafts along with the
queue; generate suggestions again after recovery.

On web, select or drop multiple files to queue them. The first file opens
automatically if no track is active. Use **Open next track** to replace the
active track or **Skip next track** to remove the next pending file without
processing it. Export the current preview before moving on. Pending files stay
in the tab and are not included in recovery. Only the active track is decoded
or uploaded; the whole batch does not occupy decoded audio memory. The browser
queue is sequential and has no one-click whole-queue mastering or batch export.

The desktop queue captures the active draft on selection change and snapshots
the appropriate EQ for each worker input (see `rust/src/gui/track_eq.rs`).
`web/site/mastering-queue.js` keeps file handles separate from the active
DSP session. Suggestions reuse original or pre-EQ master measurements when
available, separate from the exported audio report. The shared curve in
`rust/src/dsp/eq_suggestion.rs` avoids general tone corrections in bands
without supporting octave measurements. The upper-treble detector can still
propose a bounded cut from direct evidence. Applying a proposal remains
explicit, and the algorithm does not infer instruments or restore missing detail.

Native preview preparation shares the already measured automatic master when
manual EQ is inactive and the output peak guard would make no change. Active
EQ or required peak trim still uses the full render and verification path.

A December 2, 2026 Windows release check ran two repetitions per build on
three local stereo mixes (180–269 seconds). Master preview took 9–20% less
time. All matched excerpts and corresponding WAV/MP3 deliveries were
byte-identical before and after the shortcut. Analyze and Export were timed
separately and did not receive an algorithm change.

For a local quality check, the opt-in `mastering_quality_probe` example times
decode, Analyze, native Master preview, and checked WAV 24-bit and MP3 exports.
Pass a new output directory, a repetition count, and one or more local audio
files. It saves aligned, loudness-matched A/B excerpts from the same automatic
master, where B applies the proposed EQ. Keep the generated audio and reports
outside the repository. They support listening comparisons; measured
loudness and true peak do not decide whether the tone is preferable.

```text
cargo run --locked --release --no-default-features --manifest-path rust/Cargo.toml --example mastering_quality_probe -- NEW_OUTPUT_DIR 2 "mix.wav"
```
