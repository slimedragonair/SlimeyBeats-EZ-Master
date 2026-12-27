const MAX_ENVELOPES = 256;
const MAX_REQUESTS = 4;
const DEFERRED = { deferred: true };

// Source PCM is immutable within a project. Edits to the arrangement do not
// invalidate an envelope with the same source interval and bin count.
export function createArrangementWaveformCache(request, redraw) {
    const cached = new Map(), pending = new Set(), wanted = new Map();
    let project = 0, revision, disposed = false;
    function beginFrame(nextRevision) {
        revision = nextRevision;
        wanted.clear();
    }
    function get(asset, first, last, bins) {
        const key = JSON.stringify([project, asset, first, last, bins]);
        // Admit a stable subset even if one viewport shows hundreds of tiny
        // clips. An evicted result must not start an endless redraw/refetch loop.
        if (!wanted.has(key) && wanted.size >= MAX_ENVELOPES) return DEFERRED;
        wanted.set(key, { asset, first, last, bins });
        const entry = cached.get(key);
        if (!entry) return null;
        cached.delete(key);
        if (entry.failedRevision !== undefined && entry.failedRevision !== revision) return null;
        cached.set(key, entry);
        return entry.value;
    }
    function finishFrame() {
        for (const [key, { asset, first, last, bins }] of wanted) {
            if (pending.size >= MAX_REQUESTS) break;
            if (cached.has(key) || pending.has(key)) continue;
            pending.add(key);
            const requestedRevision = revision;
            function save(entry) {
                if (disposed || !wanted.has(key)) return;
                cached.set(key, entry);
                if (cached.size > MAX_ENVELOPES) cached.delete(cached.keys().next().value);
            }
            // Invoke the adapter now so it captures the current project and
            // revision. A late reply can only satisfy the matching project key.
            let task;
            try { task = request(asset, { start_frame: first, end_frame: last, bins }); }
            catch (error) { task = Promise.reject(error); }
            Promise.resolve(task).then(value => {
                if (!Array.isArray(value?.peaks) || value.peaks.some(pair =>
                    !Array.isArray(pair) || pair.length !== 2 || !pair.every(Number.isFinite)))
                    throw new Error("The source waveform metadata is invalid.");
                save({ value });
            }).catch(error => {
                save({ value: { error: error.message || String(error) }, failedRevision: requestedRevision });
            }).finally(() => {
                pending.delete(key);
                if (!disposed && wanted.size) redraw();
            });
        }
    }
    function reset() { ++project; cached.clear(); wanted.clear(); }
    return {
        beginFrame, get, finishFrame, reset,
        metrics: () => ({ cached_envelopes: cached.size, pending_envelopes: pending.size }),
        dispose() { disposed = true; reset(); pending.clear(); },
    };
}
