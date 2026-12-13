// The worker and server both measure the automatic preview before live EQ.
// Browser export can overwrite report.output with decoded file measurements.
const finite = Number.isFinite;
const reading = (value, unit) => finite(value) ? `${value.toFixed(2)} ${unit}` : "unavailable";
const levels = (lufs, peak) => `${reading(lufs, "LUFS")} · ${reading(peak, "dBTP")}`;
const rate = (hz) => Number.isInteger(hz) && hz > 0 ? `${hz} Hz` : "unavailable";
const conversion = (from, to) => from && to && from !== to ? `${from} → ${rate(to)}` : rate(to);

function eqKey(settings) {
    const bands = settings?.manual_eq?.filter(b => b.on && (Math.abs(b.gain) > 1e-9 || b.type?.endsWith("cut")))
        .map(b => [b.type, b.freq, b.gain, b.q]) ?? [];
    const output = settings?.eq_output_db ?? 0;
    return bands.length || output ? JSON.stringify([bands, output, settings.eq_hold_loudness]) : "";
}

function guidance({ stale, live, skipped, cap, requested, measured, limited, reference, delivered }) {
    if (stale) return "Previous master · Re-master to apply the new direction or reference.";
    if (skipped) return "Silent or very short input · Makeup skipped. Check the source and duration.";
    if (finite(cap)) {
        const state = finite(requested) && finite(measured) && measured < requested
            ? "Quieter than requested" : "Target reduced";
        return `${state} · Gain cap +${cap.toFixed(1)} dB. Check the input level.`;
    }
    if (limited) return "Peak or gain limits affected the automatic pass. Compare attacks at matched level.";
    if (live) return delivered
        ? "Meters show the preview before live EQ. Check the decoded file below."
        : "Live EQ · Meters show the earlier preview. Export to measure the final file.";
    if (finite(reference)) return "Reference loudness selected. Compare A/B at matched level.";
    return "Preview ready · Compare A/B at matched level.";
}

function delivery(file, previewRate) {
    const m = file.decoded_metrics;
    const parts = [levels(m?.integrated_lufs, m?.true_peak_dbtp), conversion(previewRate, file.sample_rate)];
    if (finite(file.safety_gain_db) && file.safety_gain_db < 0)
        parts.push(`Peak trim ${reading(file.safety_gain_db, "dB")}`);
    if (file.encode_passes > 1)
        parts.push(`${file.safety_gain_db == null ? "Peak trim · " : ""}${file.encode_passes} passes`);
    return parts.join(" · ");
}

export function masterOutcome({ report, preview, settings, stale, baseline, fileRate }) {
    const { configuration, limiter, input } = report;
    const detail = report.log?.find(stage => stage.detail?.target_decision)?.detail;
    const target = detail?.target_decision;
    const requested = target?.requested_lufs ?? configuration?.target_lufs ?? baseline?.target_lufs;
    const reference = target?.reference_lufs;
    const cap = target?.gain_limited === true ? target.max_makeup_db : null;
    const skipped = detail?.makeup_skipped === true || (report.safety_attempts === 0 &&
        (input?.metrics?.integrated_lufs <= -69.5 || input?.duration_s * input?.sample_rate < 1024));
    const ran = !skipped && (report.safety_attempts > 0 || limiter?.iterations > 0 ||
        report.log?.some(stage => stage.module === "limiter"));
    const limited = ran && limiter?.reachable === false;
    const eq = eqKey(settings);
    const live = Boolean(eq);
    const previous = stale || (configuration?.manual_eq && eqKey(configuration) !== eq);
    const delivered = !previous && report.exports?.some(file => finite(file.decoded_metrics?.integrated_lufs));
    const measured = preview?.metrics?.integrated_lufs;
    const summary = guidance({ stale, live, skipped, cap, requested, measured, limited, reference, delivered });
    const rows = [["Requested", reading(requested, "LUFS")]];
    if (finite(reference)) rows.push(["Reference", reading(reference, "LUFS")]);
    rows.push(["Effective target", skipped ? "Not applied (peak guard only)"
        : reading(report.target_lufs, "LUFS") + (finite(cap) ? ` · gain cap +${cap.toFixed(1)} dB` : "")]);
    if (!skipped) rows.push(["Before manual EQ", ran
        ? levels(limiter?.out_lufs, limiter?.out_tp_dbtp) + (limited ? " · peak or gain limits" : "")
        : "unavailable"]);
    rows.push([live || stale ? "Previous preview" : "Measured preview", levels(measured, preview?.metrics?.true_peak_dbtp)]);
    rows.push(["Ceiling", reading(report.ceiling_dbtp, "dBTP")]);
    rows.push(["Source file", rate(fileRate)], ["Decoded input", conversion(fileRate, input?.sample_rate)],
        ["Preview", conversion(input?.sample_rate, preview?.sample_rate)]);
    if (configuration?.eq_final_trim_db < 0)
        rows.push(["Final EQ peak trim", reading(configuration.eq_final_trim_db, "dB")]);
    if (!report.exports?.length) rows.push(["Decoded file", "No readings available"]);
    for (const file of report.exports ?? []) {
        const label = `Decoded ${file.format?.toUpperCase() || "file"}${previous ? " (previous revision)" : ""}`;
        rows.push([label, delivery(file, preview?.sample_rate)]);
    }
    return { summary, rows, live, warning: Boolean(stale || live || skipped || finite(cap) || limited) };
}
