import { frameSeconds, songTimeToFrame } from "./arrangement-timeline-state.js";
import { splitClipEdit, trimWithinClip } from "./arrangement-timeline-commands.js";
import { setText } from "./arrangement-timeline-fields.js";

const ACTIONS = {
    split: ["Split clip", "Split clip"],
    trim: ["Trim clip", "Apply trim"],
    rename: ["Rename clip", "Save name"],
    delete: ["Delete clip", "Delete clip"],
};

export function wireArrangementClipActions(host, { model, locked, position, command, reveal, status, restoreFocus }) {
    const $ = name => host.querySelector(`[data-arr="${name}"]`);
    const dialog = $("clip-actions-sheet"), form = $("clip-actions-form"), title = $("clip-actions-title");
    const error = $("clip-actions-error"), apply = $("clip-actions-apply");
    const splitTime = $("clip-action-split-time"), trimStart = $("clip-action-trim-start"), trimEnd = $("clip-action-trim-end");
    const nameInput = $("clip-action-name"), close = $("clip-actions-close"), back = $("clip-actions-back");
    const fields = [...form.querySelectorAll("button,input")].filter(element => element !== close && element !== back);
    let draft = null, mode = null, applying = false;

    function message(text) { setText(error, text); error.hidden = !text; }
    function current() { return draft && model().revision === draft.revision && model().clip(draft.id); }
    function sync() {
        if (!dialog.open) return;
        const stale = !current(), disabled = stale || locked() || applying;
        if (stale && !applying) message("The arrangement changed. Close and reopen clip actions to use the current clip.");
        close.disabled = back.disabled = applying;
        for (const field of fields) field.disabled = disabled;
    }
    function time(frame) { return frameSeconds(frame, model().rate); }
    function playhead() { return Math.round(position() || 0); }
    function setView(action) {
        mode = action;
        const heading = ACTIONS[action]?.[0] || "Clip actions";
        setText(title, heading); dialog.setAttribute("aria-label", heading);
        for (const key of Object.keys(ACTIONS)) $("clip-action-" + key).hidden = key !== action;
        $("clip-actions-list").hidden = !!action;
        $("clip-actions-footer").hidden = !action;
        setText(apply, ACTIONS[action]?.[1] || "");
        apply.classList.toggle("arr-delete-clip", action === "delete");
        message("");
    }
    function openAction(action) {
        const entry = current();
        if (!entry || locked() || applying) return;
        const clip = entry.clip, at = playhead();
        if (action === "split") splitTime.value = at > clip.start_frame && at < clip.end_frame ? time(at) : "";
        if (action === "trim") { trimStart.value = time(clip.start_frame); trimEnd.value = time(clip.end_frame); }
        if (action === "rename") {
            nameInput.value = clip.name || "";
            nameInput.placeholder = model().sourceNames.get(clip.source_id) || "Audio clip";
        }
        setView(action); sync();
        // Announce the new view without popping the mobile keyboard open.
        title.focus();
    }
    function dismiss() { draft = null; if (dialog.open) dialog.close(); }
    $("clip-actions").onclick = () => {
        const data = model(), entry = data.clip();
        if (!entry || locked() || dialog.open) return;
        draft = { revision: data.revision, id: entry.clip.id };
        const name = entry.clip.name || data.sourceNames.get(entry.clip.source_id) || "Audio clip";
        setText($("clip-actions-label"), `${name} · ${time(entry.clip.start_frame)}–${time(entry.clip.end_frame)} s`);
        setView(null); dialog.showModal(); sync();
        close.focus({ preventScroll: true });
    };
    for (const action of Object.keys(ACTIONS)) $("clip-menu-" + action).onclick = () => openAction(action);
    close.onclick = dismiss;
    back.onclick = () => {
        const previous = mode;
        setView(null); sync();
        const button = $("clip-menu-" + previous);
        (button.disabled ? close : button).focus();
    };
    dialog.oncancel = event => { if (applying) event.preventDefault(); };
    dialog.onclose = () => { if (!dialog.open) restoreFocus(); };
    form.oninput = () => { if (current() && !applying) message(""); };
    function setFromPosition(field, kind) {
        const clip = current()?.clip; if (!clip) return;
        const at = kind === "middle" ? clip.start_frame + Math.floor((clip.end_frame - clip.start_frame) / 2) : playhead();
        const min = clip.start_frame + (kind === "start" ? 0 : 1);
        const max = clip.end_frame - (kind === "end" ? 0 : 1);
        if (at < min || at > max) {
            message(kind === "middle" ? "This clip is too short to split." : "Place the playhead within this clip, or enter a time.");
            return;
        }
        field.value = time(at); message("");
    }
    $("clip-action-split-playhead").onclick = () => setFromPosition(splitTime, "split");
    $("clip-action-split-middle").onclick = () => setFromPosition(splitTime, "middle");
    $("clip-action-trim-start-playhead").onclick = () => setFromPosition(trimStart, "start");
    $("clip-action-trim-end-playhead").onclick = () => setFromPosition(trimEnd, "end");
    function editFor(entry) {
        const clip = entry.clip, rate = model().rate;
        if (mode === "trim") return trimWithinClip(clip, songTimeToFrame(trimStart.value, rate), songTimeToFrame(trimEnd.value, rate));
        if (mode === "split") return splitClipEdit(clip, songTimeToFrame(splitTime.value, rate), crypto.randomUUID());
        if (mode === "rename") {
            const name = nameInput.value.trim() || null;
            return name === (clip.name ?? null) ? null : { kind: "set_clip_name", clip_id: clip.id, name };
        }
        return { kind: "delete_clip", clip_id: clip.id };
    }
    form.onsubmit = async event => {
        event.preventDefault();
        if (!mode || applying || locked() || !dialog.open) return;
        const entry = current(), savedDraft = draft;
        if (!entry) { sync(); return; }
        let edit;
        try { edit = editFor(entry); }
        catch (failure) { message(failure.message); return; }
        if (!edit) { dismiss(); return; }
        applying = true; message(""); sync();
        try {
            const saved = await command(edit);
            if (savedDraft !== draft || !dialog.open) return;
            if (!saved) { message(status() || "The edit could not be applied. Your changes are kept here."); return; }
            if (edit.kind === "delete_clip") {
                const clips = [...entry.lane.clips].sort((a, b) => a.start_frame - b.start_frame);
                const index = clips.findIndex(clip => clip.id === edit.clip_id);
                const next = clips[index + 1] || clips[index - 1];
                if (next) reveal(next.id);
            } else reveal(edit.new_clip_id || edit.clip_id);
            dismiss();
        } finally { applying = false; sync(); }
    };
    return { sync, close: dismiss };
}
