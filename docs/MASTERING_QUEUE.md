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
