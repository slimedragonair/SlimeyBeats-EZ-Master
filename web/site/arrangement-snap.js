// Same edit geometry as native: nearest legal edge; ties favor the playhead.
export function snapFrame(model, candidate, { clip, duration = 0, min = 0,
    max = Number.MAX_SAFE_INTEGER, playhead, tolerance }) {
    let best, distance = Infinity, priority = 2;
    function consider(target, rank) {
        for (const frame of duration ? [target, target - duration] : [target]) {
            if (!Number.isSafeInteger(frame) || frame < min || frame > max) continue;
            const delta = Math.abs(frame - candidate);
            if (delta <= tolerance && (delta < distance ||
                (delta === distance && (rank < priority || (rank === priority && frame < best))))) {
                best = frame; distance = delta; priority = rank;
            }
        }
    }
    consider(playhead, 0);
    for (const lane of model.lanes) for (const other of lane.clips) if (other.id !== clip) {
        consider(other.start_frame, 1); consider(other.end_frame, 1);
    }
    return best ?? candidate;
}
