# Mastering tracks and EQ

On desktop, add one or several independent mixes under **Mastering tracks**.
**Selected track** runs Analyze and Master for the highlighted mix. Switch
to **Whole queue** to run those actions in order on every queued mix.
**Export selected master** still saves one preview. Use Studio → Tracks when
several files should be edited and mixed into one song.

With multiple desktop tracks, open **Review queue**. Select a song on the
left, audition B, and check the versions you want. Each row shows its planned
file names, formats, delivery rate, measured preview levels and listening flags.
**Back to settings** returns to the controls. Changing processing, EQ, polarity
or delivery options clears affected approvals. Select a pending EQ revision
to finish measuring it; explicitly re-master a changed direction.

**Export reviewed tracks** saves checked previews in order, with no re-master
or album normalization. Existing names get numbered; the list shows actual
saved names and any failures. **Cancel** stops at a safe point. Fix the write
problem, then use **Retry missing deliveries** with the same choices. It checks
saved paths and resumes missing formats or reports without redoing completed
files. Reviews and retry records last for this desktop session only.

Each new mix starts with flat manual EQ, zero EQ output gain and default
loudness compensation. Returning to a desktop queue entry restores its own
accepted bands, level controls and right-channel polarity. Other processing,
reference and delivery choices stay shared. Local recovery saves drafts with the
queue; generate suggestions again after recovery.

On web, select or drop multiple files to queue them. The first file opens
automatically if no track is active. Use **Open next track** to replace the
active track or **Skip next track** to remove the next pending file without
processing it. Export the current preview before moving on. Pending files stay
in the tab and are not included in recovery. Only the active track is decoded
or uploaded; the whole batch does not occupy decoded audio memory. The browser
queue is sequential and has no one-click whole-queue mastering or batch export.

The desktop queue captures the active draft on selection change and snapshots
the appropriate EQ and polarity for each worker input (see `rust/src/gui/track_eq.rs`).
`rust/src/gui/export_queue/` checks each measured revision and its settings,
then hands shared audio references to a single worker. Both desktop export
actions use `eq_jobs::export_prepared` and the same decoded peak checks.
`web/site/mastering-queue.js` keeps file handles separate from the active
DSP session. Suggestions reuse original or pre-EQ master measurements when
available, separate from the exported audio report. The shared curve in
`rust/src/dsp/eq_suggestion.rs` avoids general tone corrections in bands
without supporting octave measurements. The upper-treble detector can still
propose a bounded cut from direct evidence. Applying a proposal remains
explicit, and the algorithm does not infer instruments or restore missing detail.

In the mastering workspace, **No change recommended** means the automatic master
(or original mix if there is no master) did not show enough evidence to
justify a cut. A profile difference on its own does not qualify: the measured
region needs a peak above both neighboring octaves, or the separate detector
needs sustained or repeated upper-treble evidence. A no-change result keeps
the current EQ and has no **Apply curve** action. It does not certify the mix.
**Gentler** caps the entire proposed curve at **1.5 dB**. **Louder** still
requires evidence, with the original per-band and upper-treble safeguards.
These rules apply to mastering suggestions; manual EQ and Studio's scoped EQ
remain separate. For integrations, `no_change: true` means keep current EQ,
not apply the compatibility array of flat bands. Older server builds without a
capped proposal are refused in Gentler mode; local suggestions still work.

The December 2, 2026 retest found no change on all five finished-mix candidates
and on the original contrast track. A deliberately boosted copy of a real mix
still triggered a 1.5 dB correction. Full-spectrum tests also checked
overlapping bands and sustained treble controls at 32–96 kHz. This qualifies the
tested decisions and cap, without establishing a listening preference.

Native preview preparation shares the already measured automatic master when
manual EQ is inactive and the output peak guard would make no change. Active
EQ or required peak trim still uses the full render and verification path.

A December 2, 2026 Windows release check ran two repetitions per build on
three local stereo mixes (180–269 seconds). Master preview took 9–20% less
time. All matched excerpts and corresponding WAV/MP3 deliveries were
byte-identical before and after the shortcut. Analyze and Export were timed
separately and did not receive an algorithm change.

Native Export now borrows prepared PCM when the output rate is unchanged and
the peak guard needs no attenuation. It only allocates a new copy when
resampling, trimming or retrying an encode requires owned samples. The
pre-encode guard uses the same true-peak reconstruction as the full report.
Final files are still decoded and fully measured before saving.

A follow-up Windows release benchmark compared three WAV and MP3 saves for
each of three real mixes, plus a hot resampled WAV/FLAC/MP3 control. All 21
corresponding files and decoded measurements matched the previous build.
The hot MP3 still needed two passes. In the main timing run MP3 took about
7% less time; WAV wall times varied by run and source.

**Analyze → Master** can reuse the original-track analysis in desktop and
local browser mastering. Desktop still reopens the selected file and compares
the decoded PCM bit for bit before using a measurement. Both paths require the
same resolved tonal profile, including values inside a custom profile.
Current mastering controls and reference measurements still drive the render,
and output safety measurements still run. Recovery files do not supply trusted
cache entries; replacement audio or a changed profile gets measured again.

The December 2, 2026 Windows retest used two alternating-order pairs per mix.
Across the same three real mixes, Master took 0.38–0.88 seconds less after
Analyze, including the file reopen and 10–13 ms PCM match. Pre-EQ and final
PCM, non-timing report fields, and saved WAV and MP3 files matched exactly.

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
