import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { masterOutcome } from "./master-outcome.js";
import { sourceRate } from "./master-source-rate.js";

const fixture = name => new URL(`../../examples/audio/${name}`, import.meta.url);
const demo = JSON.parse(await readFile(fixture("demo-master.report.json"), "utf8"));
const preview = { sample_rate: 48000, metrics: { integrated_lufs: -14, true_peak_dbtp: -1.2 } };
const decision = { requested_lufs: -14, reference_lufs: null, max_makeup_db: 18, gain_limited: false };
function result(fields = {}, context = {}) {
    const report = {
        input: { sample_rate: 48000 }, output: preview, target_lufs: -14, ceiling_dbtp: -1,
        log: [{ module: "limiter", detail: { target_decision: decision } }],
        limiter: { reachable: true, iterations: 1, out_lufs: -14, out_tp_dbtp: -1.2 },
        ...fields,
    };
    const outcome = masterOutcome({ report, preview, ...context });
    return { ...outcome, rows: Object.fromEntries(outcome.rows) };
}

test("bundled legacy demo reports its effective level without inventing a profile request", () => {
    const { rows, summary } = result(demo, { preview: demo.output });
    assert.equal(rows.Requested, "unavailable");
    assert.equal(rows["Effective target"], "-14.00 LUFS");
    assert.match(rows["Decoded WAV24"], /44100 Hz/);
    assert.match(summary, /Compare A\/B/);
});

test("gain cap and reference survive a different measured level and changed direction", () => {
    const report = { target_lufs: -48.6, notes: ["ignore arbitrary text"],
        log: [{ module: "limiter", detail: { target_decision: { ...decision, reference_lufs: -16, gain_limited: true } } }],
        limiter: { reachable: false, iterations: 1, out_lufs: -54.7, out_tp_dbtp: -40 } };
    const context = { preview: { metrics: { integrated_lufs: -54.7 } }, settings: { target_lufs: -10 } };
    const { rows, summary } = result(report, context);
    assert.match(summary, /Quieter than requested.*\+18\.0 dB.*input/);
    assert.equal(rows.Requested, "-14.00 LUFS");
    assert.equal(rows.Reference, "-16.00 LUFS");
    assert.match(rows["Effective target"], /-48\.60 LUFS/);
    assert.match(rows["Measured preview"], /-54\.70 LUFS/);
    assert.match(result(report, { ...context, stale: true }).summary, /Previous master.*Re-master/);
});

test("a limiter miss, skipped makeup and absent evidence have different guidance", () => {
    const report = { limiter: { reachable: false, iterations: 3, out_lufs: -17 } };
    assert.match(result(report).summary, /Peak or gain limits/);
    const silent = result({ log: [{ module: "peak_guard", detail: { target_decision: decision, makeup_skipped: true } }],
        limiter: { reachable: false, out_lufs: 0 } });
    assert.match(silent.summary, /Makeup skipped/);
    assert.equal(silent.rows["Before manual EQ"], undefined);
    assert.match(silent.rows["Effective target"], /Not applied/);
    const sanitized = result({ log: [], limiter: {}, target_lufs: -48, notes: ["Gain cap +18 dB"] },
        { baseline: { target_lufs: -15 }, preview: { metrics: { integrated_lufs: -55 } } });
    assert.equal(sanitized.rows.Requested, "-15.00 LUFS");
    assert.equal(sanitized.rows["Before manual EQ"], "unavailable");
    assert.doesNotMatch(sanitized.summary, /cap|limits|skipped/i);
});

test("live EQ, decoded MP3 trim and automatic preview remain distinct across edits", () => {
    const settings = { manual_eq: [{ type: "low_cut", gain: 0, on: true }], eq_output_db: -3 };
    const decoded = { integrated_lufs: -17.5, true_peak_dbtp: -1.1 };
    const report = { configuration: { ...settings, eq_final_trim_db: -0.1 }, output: { metrics: decoded },
        exports: [{ format: "mp3", decoded_metrics: decoded, sample_rate: 48000, encode_passes: 2, safety_gain_db: -0.4 }] };
    const { rows, live, summary } = result(report, { settings });
    assert.equal(live, true);
    assert.match(summary, /Check the decoded file/);
    assert.match(result(report, { settings: { ...settings, eq_output_db: -4 } }).summary, /Export to measure/);
    assert.match(rows["Previous preview"], /-14\.00 LUFS/);
    assert.match(rows["Decoded MP3"], /-17\.50 LUFS.*-1\.10 dBTP.*-0\.40 dB.*2 passes/);
    assert.equal(rows["Final EQ peak trim"], "-0.10 dB");
    const reset = result(report, { settings: { manual_eq: [], eq_output_db: 0 } });
    assert.equal(reset.live, false);
    assert.ok(reset.rows["Decoded MP3 (previous revision)"]);
    assert.match(reset.rows["Measured preview"], /-14\.00 LUFS/);
    assert.equal(result({}, { settings: { ...settings, eq_output_db: 0 } }).live, true);
});

test("decoded rate is not misrepresented as the original file rate", async () => {
    const fileRate = await sourceRate(new Blob([await readFile(fixture("demo-input.wav"))]));
    assert.equal(fileRate, 44100);
    assert.equal(result({}, { fileRate }).rows["Decoded input"], "44100 → 48000 Hz");
    assert.equal(await sourceRate({ name: "recovered.wav" }), null);
    assert.equal(await sourceRate(new Blob(["RIFF incomplete"])), null);
    assert.equal(result().rows["Source file"], "unavailable");
});
