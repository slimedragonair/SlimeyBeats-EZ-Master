import { frameSeconds, songTimeToFrame } from "./arrangement-timeline-state.js";
import { setText } from "./arrangement-timeline-fields.js";

export const arrangementAuditionControls = `
 <div class="arr-audition" role="group" aria-label="Arrangement listening controls">
  <button type="button" data-arr="loop-selection" aria-pressed="false">Loop selection</button>
  <button type="button" data-arr="match-compare" aria-pressed="false">Match A/B loudness</button>
 </div>`;

export const arrangementAuditionRange = `
 <details data-arr="audition-range"><summary>Set listening range</summary>
  <div data-arr="audition-range-fields">
   <div class="arr-fields">
    <label>From (seconds)<input data-arr="audition-start" inputmode="decimal" placeholder="e.g. 20"></label>
    <label>Until (seconds)<input data-arr="audition-end" inputmode="decimal" placeholder="e.g. 28"></label>
   </div>
   <div class="arr-actions">
    <button type="button" data-arr="audition-set">Set range</button>
    <button type="button" data-arr="audition-use-clip">Use selected clip</button>
    <button type="button" data-arr="audition-clear">Clear range</button>
   </div>
  </div>
 </details>`;

export function wireArrangementAudition(host, { model, getSource, locked, run, repaint, notice }) {
    const $ = name => host.querySelector(`[data-arr="${name}"]`);
    let rangeKey = "", pending = false;
    const selection = () => model.hasRange ? { start_frame: model.start, end_frame: model.end } : null;
    const signature = range => range ? `${range.start_frame}:${range.end_frame}` : "";
    const label = range => `${(range.start_frame / model.rate).toFixed(2)}–${(range.end_frame / model.rate).toFixed(2)} s`;
    function applyRange(first, last) {
        try {
            model.setRange(first, last);
            repaint();
        } catch (error) { notice(error.message, true); }
    }
    $("audition-set").onclick = () => {
        if (locked()) return;
        try { applyRange(songTimeToFrame($("audition-start").value, model.rate),
            songTimeToFrame($("audition-end").value, model.rate)); }
        catch (error) { notice(error.message, true); }
    };
    for (const field of ["audition-start", "audition-end"]) $(field).onkeydown = event => {
        if (event.key === "Enter") { event.preventDefault(); $("audition-set").click(); }
    };
    $("audition-use-clip").onclick = () => {
        const clip = model.clip()?.clip;
        if (!locked() && clip) applyRange(clip.start_frame, clip.end_frame);
    };
    $("audition-clear").onclick = () => {
        if (!locked()) { model.start = model.end = 0; repaint(); }
    };
    $("loop-selection").onclick = async () => {
        const source = getSource();
        if (locked() || pending || !source?.setLoop) return;
        const range = source.loop ? null : selection();
        pending = true; sync();
        try { await source.setLoop(range); }
        catch (error) { notice(error.message, true); }
        finally { pending = false; repaint(); }
    };
    $("match-compare").onclick = () => {
        const source = getSource();
        if (locked() || pending || !source?.measureMatch) return;
        if (source.match) { source.clearMatch(); repaint(); return; }
        const range = selection(), revision = model.revision;
        void run("Measuring A and B for listening…", async signal => {
            const result = await source.measureMatch(range, revision, signal);
            if (result) notice("A/B loudness matched for listening. Export is unchanged.");
            return !!result;
        });
    };
    function sync() {
        const source = getSource(), range = selection(), key = signature(range), busy = locked() || pending;
        if (rangeKey !== key) {
            rangeKey = key;
            for (const [field, frame] of [["audition-start", range?.start_frame], ["audition-end", range?.end_frame]])
                $(field).value = frame == null ? "" : frameSeconds(frame, model.rate);
            // A measured selection can become stale even without a document edit.
            source?.clearMatch?.();
        }
        const validLoop = range && range.end_frame - range.start_frame >= model.rate * .1 &&
            range.end_frame <= (source?.side_duration_frames || 0);
        $("loop-selection").disabled = busy || !source?.setLoop || (!source.loop && !validLoop);
        $("match-compare").disabled = busy || !source?.measureMatch || !model.frames;
        $("loop-selection").title = !source?.setLoop ? "Looping is available in Local mode." : "Set a range of at least 0.1 seconds to loop.";
        $("match-compare").title = !source?.measureMatch ? "Loudness matching is available in Local mode." : "Measure the first 30 seconds of the selection or shared song time.";
        $("loop-selection").setAttribute("aria-pressed", String(!!source?.loop));
        $("match-compare").setAttribute("aria-pressed", String(!!source?.match));
        $("audition-use-clip").disabled = busy || !model.clip();
        $("audition-set").disabled = $("audition-clear").disabled = busy;
        const messages = [];
        if (source?.loop) {
            messages.push(`Loop: ${label(source.loop)}${source.loop.end_frame > source.side_duration_frames ? " (outside this side)" : ""}`);
            if (validLoop && key !== signature(source.loop)) messages.push("Toggle Loop to use the new range.");
        }
        if (source?.match) messages.push(`Matched over ${label(source.match.range)} · listening only`);
        if (source && !source.setLoop && !source.measureMatch) messages.push("Loop and level matching require Local mode.");
        else if (source && !range && !source.loop) messages.push("Use Range or Set listening range to choose what repeats.");
        else if (source && range && !source.loop && !validLoop) messages.push("Choose at least 0.1 seconds within the active side to loop.");
        setText($("audition-status"), messages.join(" · ")); $("audition-status").hidden = !messages.length;
    }
    return { sync };
}
