import { frameNumber, frameSeconds, songTimeToFrame, trackLabel } from "./arrangement-timeline-state.js";
import { setOptions, setText } from "./arrangement-timeline-fields.js";
import { snapFrame } from "./arrangement-snap.js";

const NUDGE_SECONDS = 0.1;

export function wireArrangementClipMove(host, { model, locked, position, command, reveal, status, restoreFocus }) {
    const $ = name => host.querySelector(`[data-arr="${name}"]`);
    const dialog = $("move-sheet"), lane = $("move-lane"), start = $("move-start"), error = $("move-error");
    let draft = null, applying = false;
    function message(text) { setText(error, text); error.hidden = !text; }
    function setTime(frame) { start.value = frameSeconds(frame, model().rate); message(""); }
    function sync() {
        if (!dialog.open || !draft) return;
        const stale = model().revision !== draft.revision;
        if (stale && !applying) message("The arrangement changed. Cancel and open Move clip again to use its current timing.");
        for (const name of ["move-lane", "move-start", "move-zero", "move-cursor", "move-snap", "move-back", "move-forward", "move-apply"])
            $(name).disabled = applying || locked() || stale;
        $("move-cancel").disabled = applying;
    }
    $("move-clip").onclick = () => {
        const data = model(), selected = data.clip();
        if (!selected || locked() || dialog.open) return;
        draft = { id: selected.clip.id, revision: data.revision, start: selected.clip.start_frame, lane: selected.lane.id };
        setText($("move-label"), selected.clip.name || data.sourceNames.get(selected.clip.source_id) || "Selected clip");
        setOptions(lane, data.lanes.map((target, i) => [target.id, trackLabel(target, i)]), selected.lane.id);
        setTime(draft.start); dialog.showModal(); sync();
    };
    $("move-cancel").onclick = () => dialog.close();
    dialog.oncancel = event => { if (applying) event.preventDefault(); };
    dialog.onclose = () => { if (!dialog.open) restoreFocus(); };
    $("move-zero").onclick = () => setTime(0);
    $("move-cursor").onclick = () => setTime(frameNumber(Math.max(0, Math.round(position() || 0))));
    $("move-snap").onclick = () => {
        try {
            const data = model(), clip = data.clip(draft.id).clip;
            const at = songTimeToFrame(start.value, data.rate);
            const snapped = snapFrame(data, at, { clip: clip.id, duration: clip.end_frame - clip.start_frame,
                playhead: Math.round(position()), tolerance: Math.round(data.rate * .25) });
            if (snapped === at) message("No closer snap point within 0.25 seconds.");
            else setTime(snapped);
        } catch (failure) { message(failure.message); }
    };
    for (const [name, direction] of [["move-back", -1], ["move-forward", 1]]) $(name).onclick = () => {
        try {
            const rate = model().rate, frame = songTimeToFrame(start.value, rate);
            setTime(frameNumber(Math.max(0, frame + direction * Math.round(rate * NUDGE_SECONDS))));
        } catch (failure) { message(failure.message); start.focus(); }
    };
    $("move-form").onsubmit = async event => {
        event.preventDefault();
        if (!draft || applying || locked()) return;
        const data = model(), current = draft;
        if (current.revision !== data.revision) { sync(); return; }
        let next;
        try { next = data.movePreview(current.id, songTimeToFrame(start.value, data.rate), lane.value); }
        catch (failure) { message(failure.message); start.focus(); return; }
        if (next.clip.start_frame === current.start && next.lane_id === current.lane) { dialog.close(); return; }
        applying = true; message(""); sync();
        try {
            const saved = await command({ kind: "move_clip", clip_id: current.id, lane_id: next.lane_id, start_frame: next.clip.start_frame });
            if (draft !== current || !dialog.open) return;
            if (saved) { dialog.close(); reveal(current.id); }
            else message(status() || "The move could not be applied. Your draft was kept.");
        } finally { applying = false; sync(); }
    };
    return { sync, close() { draft = null; if (dialog.open) dialog.close(); } };
}
