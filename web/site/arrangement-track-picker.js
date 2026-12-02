import { frameSeconds, trackLabel } from "./arrangement-timeline-state.js";
import { setText } from "./arrangement-timeline-fields.js";

const TRACK_PAGE = 24;

export function wireArrangementTrackPicker(host, { model, locked, selectLane, selectClip, reorder, restoreFocus }) {
    const $ = name => host.querySelector(`[data-arr="${name}"]`);
    const dialog = $("track-picker"), search = $("track-search");
    const tracks = $("track-choices"), clips = $("clip-choices");
    let limit = TRACK_PAGE, matches = [], trackKey, clipKey;
    function choice(name, detail, pressed, onClick, id) {
        const row = document.createElement("button"), label = document.createElement("strong"), info = document.createElement("small");
        row.type = "button"; row.dataset.choice = id; row.setAttribute("aria-pressed", String(pressed));
        label.textContent = name; info.textContent = detail; row.append(label, info); row.onclick = onClick;
        return row;
    }
    function replace(root, rows, fallback) {
        // Preserve keyboard focus when a selection or a reorder refreshes the rows.
        const previous = document.activeElement;
        root.replaceChildren(...rows);
        if (previous !== root && previous?.dataset.choice !== undefined && !previous.isConnected) {
            (rows.find(row => row.dataset.choice === previous.dataset.choice) || fallback).focus({ preventScroll: true });
        }
    }
    function render() {
        if (!dialog.open) return;
        const data = model(), current = data.lane(), busy = locked();
        const index = data.lanes.indexOf(current);
        const filter = search.value.trim().toLowerCase();
        const visible = matches.slice(0, limit);
        const nextTrackKey = JSON.stringify([visible.map(([lane, i]) => [lane.id, i, lane.name, lane.mute, lane.solo, lane.clips.length]), current?.id, matches.length, filter]);
        if (nextTrackKey !== trackKey) {
            trackKey = nextTrackKey;
            const rows = visible.map(([lane, i]) => choice(trackLabel(lane, i),
                [`${lane.clips.length} ${lane.clips.length === 1 ? "clip" : "clips"}`, lane.mute && "Muted", lane.solo && "Solo"].filter(Boolean).join(" · "),
                lane === current, () => { if (!locked()) selectLane(lane.id); }, lane.id));
            if (!rows.length) {
                const empty = document.createElement("p"); empty.className = "small"; empty.textContent = "No matching tracks."; rows.push(empty);
            }
            if (matches.length > limit) {
                const more = document.createElement("button");
                more.type = "button"; more.dataset.choice = ""; more.textContent = `Show more tracks (${matches.length - limit} remaining)`;
                more.onclick = () => {
                    const firstNewId = matches[limit][0].id;
                    limit += TRACK_PAGE; render();
                    [...tracks.children].find(row => row.dataset.choice === firstNewId)?.focus();
                };
                rows.push(more);
            }
            replace(tracks, rows, search);
        }
        $("picker-clips").hidden = !current;
        const nextClipKey = JSON.stringify([current?.id, current?.clips.map(clip => [clip.id, clip.name, clip.start_frame, data.sourceNames.get(clip.source_id)]), data.selectedClip]);
        if (nextClipKey !== clipKey) {
            clipKey = nextClipKey;
            replace(clips, (current?.clips || []).map((clip, i) => choice(
                clip.name || data.sourceNames.get(clip.source_id) || `Clip ${i + 1}`, `Starts at ${Number(frameSeconds(clip.start_frame, data.rate)).toFixed(2)} s`,
                clip.id === data.selectedClip, () => { if (!locked()) { selectClip(clip.id); dialog.close(); } }, clip.id,
            )), search);
        }
        if (current) setText($("picker-clip-heading"), `Clips on ${current.name}`);
        $("picker-clip-empty").hidden = !!current?.clips.length;
        $("picker-up").disabled = busy || index <= 0;
        $("picker-down").disabled = busy || index < 0 || index >= data.lanes.length - 1;
    }
    let searchKey;
    function sync() {
        if (!dialog.open) return;
        const data = model(), filter = search.value.trim().toLowerCase();
        if (searchKey?.lanes !== data.lanes || searchKey?.filter !== filter) {
            searchKey = { lanes: data.lanes, filter };
            matches = data.lanes.map((lane, i) => [lane, i]).filter(([lane, i]) => trackLabel(lane, i).toLowerCase().includes(filter));
        }
        render();
    }
    $("browse-tracks").onclick = () => {
        if (locked() || dialog.open || !model().lanes.length) return;
        search.value = ""; limit = TRACK_PAGE; searchKey = null;
        dialog.showModal(); sync();
    };
    search.oninput = () => { limit = TRACK_PAGE; sync(); };
    $("track-picker-close").onclick = () => dialog.close();
    dialog.onclose = () => { if (!dialog.open) restoreFocus(); };
    for (const direction of ["up", "down"]) $("picker-" + direction).onclick = () => void reorder(direction);
    return { sync, close() { if (dialog.open) dialog.close(); } };
}
