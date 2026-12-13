# SlimeyBeats EZ Master · Product review and next five updates

**December 13, 2026 · Local `current-work` at `8aae1fa` · Proposal, not a release**

**Recommendation:** Finish the trip from a mixed song to a file the artist trusts. Start by protecting stereo intent and explaining the result. The strongest reason to keep using this app is that it can prepare a master quickly, let you hear what it did, and leave the decision with you. Another editor, model or large rewrite would compete with that goal.

These are engineering judgments from source inspection, controlled renders and local UI tests. Reach estimates are qualitative; there is no usage telemetry here. Effort is a rough estimate for one developer familiar with this code, including targeted tests and review. It excludes packaging, rollout and waiting for listening feedback.

| Rank | Update | Why now | First useful scope | Effort |
| --- | --- | --- | --- | --- |
| 1 | Protect stereo intent | A threshold can change which musical part survives in mono | Separate polarity repair from cleanup; explicit preview | 3–5 days |
| 2 | Explain the master | Every user needs to know what changed and whether to adjust it | Requested, effective and measured levels; next action | 2–4 days |
| 3 | Make resonance correction selective | One loud moment can darken unaffected sections | Evidence by time, bounded attenuation, bypass comparison | 6–10 days |
| 4 | Open the actual editor on phones | The selected tab can show none of its controls | Navigate directly to the active tool; retain the transport | 1–3 days |
| 5 | Export a reviewed queue | Whole-queue mastering ends in one-at-a-time delivery | Desktop checklist, sequential export, failure recovery | 4–7 days |

## Implementation checkpoint · December 13, 2026

The sections below preserve the original baseline and proposal. All five changes now have local implementations. See [stereo monitoring](USER_GUIDE.md#stereo-check-development-builds), [the outcome panel](MASTERING_OUTCOMES.md), [adaptive resonance](ADAPTIVE_RESONANCE.md), [mobile navigation](MOBILE_NAVIGATION.md) and [reviewed delivery](MASTERING_QUEUE.md). The classic resonance path remains the default. The local web processing switches do not request server support.

- The Windows CLI retained the mono center at −23.0 and −23.3 dBFS on the two threshold fixtures. The unmodified full demo's default WAV and MP3 matched the original binaries' output byte for byte.
- The same band comparison against bypass measured +0.053 dB before the burst, −0.526 during it and +0.072 after it. The clean control showed 0.000 dB change in all three passages. The browser linked to 0:10.5.
- Chromium restored a previous-build recovery file containing an inverted copy and delivered the same WAV bytes. The monitor switch preserved export bytes. Explicit repair persisted through recovery but did not carry to the next import. See `web/tools/verify_mastering_choices.py` (optional `--previous-site`).
- Native tests covered revision changes, collisions, partial retries and cancellation. Phone checks exercised 12 combinations of width, text size and queue length. These do not establish a listening preference, physical phone behavior, a production server rollout, or an installer update.

## What is already working

- **Mastering.** The [shared Rust engine](../rust/src/engine/mod.rs) measures the input against a profile, can use a reference and protects transients. [The processing chain](../rust/src/engine/chain.rs) conditionally repairs audio, shapes tone and bass, controls dynamics and width, and limits peaks. Safety can try three correction strengths, scoring punch loss and increases in harshness or fizz. It does not assess every possible change to the song.
- **Editing and listening.** [Native preview](../rust/src/preview.rs) keeps the automatic master separate from the live seven-band EQ. The suggestion system can decline to recommend a change. Preserve that restraint, matched A/B and the explicit export step. Match and listening volume should never affect the saved signal.
- **Studio.** Aligned stems, timestamped [Stem Doctor](STEM_DOCTOR.md) findings, independent clips, scoped EQ, Undo, project files, Snap, loop playback and matched comparisons already cover substantial editing ground. Desktop Tracks compares with the initial import; [local browser Tracks](WEB_ARRANGEMENT_UI.md) compares with the state before the last edit. Those are different questions for the listener. Server streams lack the two local audition controls in this checkout.
- **Delivery.** [Native export](../rust/src/export.rs) decodes finished files to check peaks, can retry one encoding without attenuating other formats, and avoids filename collisions. Desktop supports WAV, FLAC and MP3. Local browser mastering offers WAV and MP3; [its playback context](../web/site/audio/player.js) runs at 48 kHz. The example entered at 44.1 kHz; native WAV kept 44.1 kHz while the browser WAV was 48 kHz. That is a format difference, not evidence of audible degradation.
- **Continuity and scope.** [Native arrangement recovery](ARRANGEMENT_RECOVERY.md) restores committed edits and history. Browser pending queue files are tab-local. The optional [server](HYBRID_STUDIO.md) handles uploaded originals and sends listening previews. The [MCP catalog](MCP_TOOL_CATALOG.md) documents 33 advertised tools plus compatibility routes. Keep these clients on the same definitions of a preview, a revision and a verified export.

## 1. Protect stereo intent

**Observed:** [Cleanup](../rust/src/engine/chain.rs) passes a single whole-song correlation test, less than −0.7, to [a right-channel inversion](../rust/src/dsp/repair.rs). This is separate from the Stereo stage. It may help a genuinely reversed recording. Low correlation alone cannot tell us whether a wide effect was intentional. The stage log also gives no indication that the inversion happened.

**Why it matters:** Inverting one channel exchanges center and side information. In the controlled input below, the centered 440 Hz tone stayed in mono at −0.69 but practically disappeared at −0.71. A listener could lose the centered part of a deliberately wide mix when speakers sum the channels.

**Build:** Keep DC removal and rumble filtering automatic. Make polarity inversion a separate, reversible choice. On a suspicious file, offer **Listen in mono → Compare polarity → Apply or keep original**. Start with an advisory, not an automatic diagnosis. Indicate the choice in the report. Keep monitoring out of export and keep existing saved previews intact. Version the older processing behavior for reproducibility.

**Acceptance:** Exercise ordinary stereo, dual mono, fully inverted copies, deliberately wide stereo and a single inverted section. Check center/side identity and mono energy before and after, including both sides of the old threshold. Confirm explicit repair restores a reversed copy, monitor-only mono leaves exported samples unchanged, and other cleanup still runs. Test desktop, WASM and headless clients; do not silently flip in unattended jobs.

## 2. Explain the master in the decision screen

**Observed:** A deliberately quiet excerpt requested −14.0 LUFS. The engine limited the target to −48.6 and achieved −54.7. The [browser overview](../web/site/app.js) showed the measurement with ordinary “Master ready” guidance. The explanation was in Report, among raw stage details. The [desktop overview](../rust/src/gui/overview.rs) already warns about limits but labels the effective target “Requested.” Desktop emphasizes loudness range under Dynamics; [web](../web/site/view.js) emphasizes crest factor. These describe different things.

**Build:** Put a concise result above Export: “Preview ready · quieter than requested. Gain protection stopped at +18 dB. Check the input level before raising limits.” Expand for the requested, reference-adjusted or gain-limited target, measured preview and decoded file values. Give a normal result one sentence too. Say exactly which dynamics metric is displayed. Show the sample rate and any conversion. Keep raw stage details behind Advanced.

Use structured values from [the report](../rust/src/report.rs), including the original intent and the limiting reason recorded at the decision point. Avoid parsing note strings or inferring a cause from the final LUFS alone. If a value is unknown, say so. Mark old readings when live EQ changes. Offer one relevant action, such as matched A/B or checking the source. Do not turn a loudness target into a quality score.

**Acceptance:** Check the demo, limited quiet file, limiter-constrained transients, silence, changed reference, edited EQ and post-encode trim. Desktop and web must describe the same evidence consistently. Preserve old report loading, recovery, and the distinction between limiter output and final EQ/export. No change to audio.

## 3. Treat a brief resonance only where it happens

**Observed:** [The detector](../rust/src/engine/planning.rs) finds peaks in an [averaged spectrum](../rust/src/analysis/spectrum.rs) and applies fixed bells. A one-second upper-mid burst added at 10–11 seconds produced a −4 dB bell at 3,056 Hz across the whole 20-second excerpt. It changed the untouched 2–8 second passage by −3.75 dB relative to a comparison band. This is distinct from the existing broad dynamic EQ and high-treble suggestion.

**Build:** First log how often and when a peak stands out from its neighbors. Keep gentle static cuts for persistent problems. For intermittent peaks, use a linked stereo envelope that releases between events; abstain on weak evidence. Share a maximum cut budget with overlapping corrective filters and dynamic EQ. Expose the most affected timestamp and a level-matched bypass so a musician can decide whether the sound was a problem. Keep the existing path available until listening tests justify a default change.

**Acceptance:** Compare clean, brief, repeated and sustained peaks, pitched leads, cymbals, vocal sibilants and silence at multiple rates. Proposed initial criterion: under 0.25 dB relative change in the untouched control passage while the marked burst is reduced. Check pumping, pre-event changes, retained note attacks, peak ceiling and processing time. Compare matched excerpts blind with real music; if preference is mixed, leave the new behavior optional.

## 4. Take phone users directly to the active tool

**Observed:** In Chromium with a mastered track and one waiting, [tab selection](../web/site/view.js) changed the selected tab, but all three tested widths left the EQ graph and first gain input below the visible window. The player remained accessible. Controls could be reached by scrolling.

| Viewport | Graph top | First active gain input | Fixed player top |
| --- | ---: | ---: | ---: |
| 320 × 720 | 928 | 1,529 | 575 |
| 390 × 844 | 1,166 | 1,664 | 699 |
| 430 × 932 | 1,097 | 1,576 | 787 |

Values are CSS pixels relative to the viewport after selecting Manual EQ from Overview with the page initially at the top. At 320 px the browser also scrolled to reach the tab.

**Build:** On explicit navigation, reveal the active pane above the player. Collapse the import queue to a track switcher while editing. Keep the selected band and gain close to the graph. Return to the last useful position for each pane; do not jump when a meter refreshes or a user is dragging. Keep the current visual identity, desktop layout and always-reachable Stop button.

**Acceptance:** Repeat with one and two files, at the sizes above, with enlarged text, keyboard navigation, reduced motion and Play active. The first gain control and context must be visible or directly focusable above the dock without scrolling through import settings. Confirm on a physical phone before calling touch playback verified.

## 5. Export a reviewed queue in one operation

**Observed:** [Desktop scope](../rust/src/gui/settings_panel.rs) includes whole-queue Analyze and Master. Export saves the selected preview. [Browser queue](../web/site/mastering-queue.js) keeps pending files, opens them sequentially and excludes them from recovery. A browser queue entry is not a prepared master.

**Build:** Start on desktop. Let artists audition, check the versions they want, then choose **Export reviewed tracks**. Show the output name, format, sample rate, measured level and outstanding warnings per song. Freeze each reviewed revision and its own EQ settings. Changing a relevant setting invalidates that approval. Reuse [the selected export path](../rust/src/gui/eq_jobs.rs) sequentially. Show completed, failed and skipped outputs; retry only missing deliveries. Never remaster, overwrite or normalize the album implicitly. Keep the single-song button.

**Acceptance:** Use three tracks including duplicate basenames, different EQs and one stale preview. Compare decoded results against separate exports under identical settings, accounting for dither. Cancel mid-queue, simulate a write error, retry and check that no completed export is duplicated. Memory should stay bounded to the existing queue plus one delivery job. Defer bulk browser downloads until there is a tested storage and recovery design.

## Evidence and limits

**Reproducing the two DSP checks:** Use the release CLI, default Neutral/Gentler and float WAV exports. No private music is necessary.

- **Center versus side:** Eight seconds at 48 kHz. Use a 440 Hz center sine with amplitude `0.15 × sqrt(1+r)` and 1,570 Hz side sine at `0.15 × sqrt(1−r)`. Set L = center + side, R = center − side. Render for r = −0.69 and −0.71. In mono (L+R)/2, the 440 Hz line measured −23.0 and −157.8 dBFS respectively in seconds 1–2. With cleanup disabled, the latter was −22.7 dBFS. This isolates a decision boundary, not how often commercial music crosses it.
- **Brief resonance:** Halve the first 20 seconds of the bundled demo. Add four sines at 2,980, 3,050, 3,120 and 3,190 Hz, amplitude 0.075 each, both channels, one-second Hann envelope at second 10. Render that file and the untouched control with and without resonance. Compare Welch band powers (4,096 samples) in seconds 2–8, 2,950–3,150 Hz relative to 900–1,200 Hz. Enabled minus disabled: −3.75 dB for the burst file, 0.00 dB for the control.
- **Quiet result:** Multiply the unmodified half-level control above by 0.01. On desktop CLI and Chromium the source measured about −66.6 LUFS and the master about −54.7. This is a stress case; gain protection did its job. The issue is how clearly the result is communicated.

**Checks run:** Fresh locked native CLI and web builds. Rust library release tests: 477 passed, zero failed, three ignored (two external bundle fixtures and Runecore). Node: 40 passing tests covering arrangement, EQ proposals, queue and recovery identity. The repository's Chromium 143 browser verification passed, including live worklet PCM, export, reference replacement, cancellation and offline analysis. Inspected 1,480 × 1,000 and compact renders. Independent FFmpeg measurements on the native demo exports: −14.0 LUFS on both, WAV −1.2 and MP3 −1.1 dBTP.

This review did not audition speakers or headphones, operate physical phones, qualify the installed desktop app, or test the live server, installer, plugins or MCP connection. It describes the local checkout. No sound improvement is claimed before listening.

**Stopping point:** Ship the stereo and outcome changes together after validation, then reassess. The phone navigation fix can proceed independently. Prototype the resonance work behind an option and keep batch delivery separate. If time is tight, the first two are a useful release by themselves.
