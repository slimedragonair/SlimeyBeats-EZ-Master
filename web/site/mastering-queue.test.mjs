import assert from "node:assert/strict";
import { test } from "node:test";
import { createMasteringQueue } from "./mastering-queue.js";
import { resetMasteringEq } from "./mastering-eq-state.js";

test("pending tracks wait for explicit import; failures and concurrent clicks cannot consume them", async () => {
    const seen = [];
    let settle;
    const queue = createMasteringQueue(file => {
        seen.push(file);
        return new Promise(resolve => { settle = resolve; });
    });
    const first = { name: "first.wav" }, second = { name: "second.mp3" };
    queue.append([first, second]);
    assert.deepEqual(seen, []);
    const pending = queue.openNext();
    assert.equal(await queue.openNext(), false);
    queue.skip();
    settle(false);
    assert.equal(await pending, false);
    assert.strictEqual(queue.next, first);
    const retry = queue.openNext();
    settle(true);
    assert.equal(await retry, true);
    assert.strictEqual(queue.next, second);
    assert.deepEqual(seen, [first, first]);
    queue.skip();
    assert.equal(queue.length, 0);
});

test("new-track EQ resets bands and levels without resetting mastering and delivery choices", () => {
    const defaults = { manual_eq: [{ gain: 0, on: true, type: "bell" }], eq_hold_loudness: true, eq_output_db: 0 };
    const settings = { manual_eq: [{ gain: 5, on: false, type: "shelf" }], eq_hold_loudness: false,
        eq_output_db: -2, profile: "my-custom-profile", formats: ["mp3"], intensity: 0.7, reference: "reference" };
    resetMasteringEq(settings, defaults);
    assert.deepEqual(settings, { ...defaults, profile: "my-custom-profile", formats: ["mp3"], intensity: 0.7, reference: "reference" });
    settings.manual_eq[0].gain = -2;
    assert.equal(defaults.manual_eq[0].gain, 0);
});
