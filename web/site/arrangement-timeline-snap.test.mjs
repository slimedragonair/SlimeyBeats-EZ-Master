import { test } from "node:test";
import assert from "node:assert/strict";
import { snapFrame } from "./arrangement-snap.js";

const model = { lanes: [{ clips: [
    { id: "self", start_frame: 100, end_frame: 300 },
    { id: "neighbor", start_frame: 500, end_frame: 800 },
] }] };
test("snap aligns either edge, excludes the moving clip, and respects bounds", () => {
    const options = { clip: "self", duration: 200, playhead: 304, tolerance: 10 };
    assert.equal(snapFrame(model, 306, options), 304);
    assert.equal(snapFrame(model, 495, options), 500);
    assert.equal(snapFrame(model, 793, { ...options, duration: 0, max: 799 }), 793);
    assert.equal(snapFrame(model, 105, options), 104);
    assert.equal(snapFrame(model, 302, options), 304);
    assert.equal(snapFrame(model, 105, { ...options, playhead: 0, duration: 0 }), 105);
    assert.equal(snapFrame(model, 300, { ...options, playhead: 900 }), 300);
});
