// Polarity is a per-recording choice. Adaptive resonance is a mastering
// direction. Only the monitoring switch may change sound without a new master.
const $ = id => document.getElementById(id);

export function setOption(settings, name, flag, enabled) {
    const modules = settings.modules;
    if (enabled) {
        (modules[name] ??= {})[flag] = true;
    } else if (modules[name]) {
        delete modules[name][flag];
        if (!Object.keys(modules[name]).length) delete modules[name];
    }
}

export function usesLocalProcessing(settings) {
    return Boolean(settings.modules?.polarity?.invert_right || settings.modules?.resonance?.adaptive);
}

export function wireMasteringChecks(player, getSettings, changed) {
    const details = $("stereo-check"), monitor = $("listen-mono");
    const polarity = $("invert-right"), adaptive = $("adaptive-resonance");
    monitor.onchange = () => {
        player.local.setMonitorMono(monitor.checked);
        refreshTitle();
    };
    function refreshTitle() {
        $("stereo-summary").textContent = monitor.checked ? "Stereo check · listening in mono"
            : polarity.checked ? "Stereo check · invert right for mastering"
            : "Stereo check";
    }
    for (const [box, module, field] of [
        [polarity, "polarity", "invert_right"],
        [adaptive, "resonance", "adaptive"],
    ]) {
        box.onchange = () => {
            setOption(getSettings(), module, field, box.checked);
            changed();
        };
    }
    let prior = null;
    const seek = $("resonance-seek");
    return ({ locked, remote, analysis, report, onError }) => {
        const resonance = report?.log?.find(stage => stage.module === "resonance" && stage.detail?.adaptive);
        const t = resonance?.detail.peak_seconds;
        seek.hidden = !resonance || player.isRemote;
        seek.disabled = locked || !Number.isFinite(t);
        if (!seek.hidden) {
            const seconds = (t % 60).toFixed(1).padStart(4, "0");
            seek.textContent = Number.isFinite(t)
                ? "Check resonance at " + Math.floor(t / 60) + ":" + seconds + " · seek"
                : "Adaptive resonance · no cut applied";
            seek.onclick = () => player.seek(Math.max(0, t - 1)).catch(error => onError(error.message, true));
        }
        const settings = getSettings();
        const stereo = !player.isRemote && analysis?.channels === 2;
        const issue = analysis?.issues?.find(item => item.key === "stereo");
        polarity.checked = Boolean(settings?.modules?.polarity?.invert_right);
        adaptive.checked = Boolean(settings?.modules?.resonance?.adaptive);
        // A server switch must still let users turn off a pending local choice.
        adaptive.disabled = locked || (remote && !adaptive.checked);
        polarity.disabled = locked || (remote && !polarity.checked);
        monitor.disabled = locked || !stereo;
        monitor.checked = stereo && Boolean(player.local.monitorMono);
        details.hidden = !stereo;
        if (prior !== analysis) {
            prior = analysis;
            $("stereo-evidence").textContent = issue?.detail || "";
            details.open = stereo && (issue?.severity > 0 || polarity.checked);
        }
        refreshTitle();
    };
}
