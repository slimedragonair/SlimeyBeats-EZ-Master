import test from "node:test";
import assert from "node:assert/strict";
import { setImmediate as settled } from "node:timers/promises";
import { createArrangementWaveformCache } from "./arrangement-waveform-cache.js";

function fixture() {
    const requests = [];
    const cache = createArrangementWaveformCache((asset, range) => new Promise((resolve, reject) =>
        requests.push({ asset, range, resolve, reject })), () => {});
    function render(revision, ...ranges) {
        cache.beginFrame(revision);
        const envelopes = ranges.map(range => cache.get(...range));
        cache.finishFrame();
        return envelopes;
    }
    return { cache, requests, render };
}
const whole = ["a", 0, 48000, 310], crop = ["a", 6000, 24000, 164];

test("source envelopes survive edits and a return from another view", async () => {
    const { cache, render, requests } = fixture(), envelope = { peaks: [[-.75, .75]] };
    render(1, whole);
    requests[0].resolve(envelope);
    await settled();
    assert.equal(render(2, whole)[0], envelope);
    render(2, crop);
    requests[1].resolve({ peaks: [[-.5, .5]] });
    await settled();
    assert.equal(render(3, whole)[0], envelope);
    assert.deepEqual(requests.map(({ range }) => range), [
        { start_frame: 0, end_frame: 48000, bins: 310 },
        { start_frame: 6000, end_frame: 24000, bins: 164 },
    ]);
    cache.dispose();
});

test("late replies cannot paint a replacement project that reuses source IDs", async () => {
    const { cache, render, requests } = fixture(), fresh = { peaks: [[-.25, .25]] };
    render(1, whole, crop);
    cache.reset();
    render(1, whole, crop);
    requests[2].resolve(fresh);
    requests[3].reject(new Error("Unavailable"));
    requests[0].resolve({ peaks: [[-.95, .95]] });
    requests[1].reject(new Error("Stale"));
    await settled();
    assert.deepEqual(render(1, whole, crop), [fresh, { error: "Unavailable" }]);
    assert.deepEqual(render(2, whole, crop), [fresh, null]);
    assert.equal(requests.length, 5);
    cache.dispose();
});

test("dense viewports bound requests and settle without repeated refetches", async () => {
    const { cache, render, requests } = fixture(), ranges = Array.from({ length: 260 }, (_, i) => ["a", i, i + 3, 3]);
    for (let i = 0; i < 256; i += 4) {
        assert.deepEqual(render(1, ...ranges).slice(-4), Array(4).fill({ deferred: true }));
        assert.equal(requests.length, i + 4);
        assert.equal(cache.metrics().pending_envelopes, 4);
        for (const request of requests.slice(i)) request.resolve({ peaks: [[0, .5]] });
        await settled();
    }
    const wider = ["b", 0, 10, 3];
    render(2, wider);
    requests.at(-1).resolve({ peaks: [[0, 1]] });
    await settled();
    render(2, wider);
    assert.deepEqual(cache.metrics(), { cached_envelopes: 256, pending_envelopes: 0 });
    assert.equal(requests.length, 257);
    cache.dispose();
});
