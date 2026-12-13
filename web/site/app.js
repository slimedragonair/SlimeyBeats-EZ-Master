import { DspClient, interleave, toBuffer } from "./dsp-client.js";
import { createPlayerRouter } from "./audio/player-router.js";
import { wireHelp } from "./help.js";
import {
    $,
    time,
    status,
    page,
    metrics,
    reportView,
    buildBands,
    download,
} from "./view.js";
import { Plots } from "./plots.js";
import { createStudio } from "./studio-app.js";
import { createUiPreferences } from "./ui-preferences.js";
import { wireControlVisibility } from "./control-visibility.js";
import { wireLearning } from "./learning.js";
import { wireViewportLayout } from "./viewport-layout.js";
import { wireJobFeedback } from "./job-feedback.js";
import { wireWorkspaceNavigation } from "./workspace-navigation.js";
import { wireMasteringQuickControls } from "./mastering-quick-controls.js";
import { wireMasteringFeedback } from "./mastering-feedback.js";
import { syncMasterOutcome } from "./master-outcome-panel.js";
import { connectRecovery, changedRecovery } from "./recovery-bridge.js";
import { masterRecoverySize, captureMasterRecovery, prepareMasterRecovery, restoreMasterFields } from "./master-recovery.js";
import { rebindMasterSignature } from "./master-recovery-identity.js";
import { verifiedMp3 } from "./audio/verified-mp3-export.js";
import { eqProfileJson } from "./session-export.js";
import { packageSession } from "./session-export-client.js";
import { serverProcessing } from "./hybrid/main-controls.js";
import { RemoteMastering } from "./hybrid/remote-mastering.js";
import { uploadWav } from "./hybrid/pcm-transfer.js";
import { wireEqSuggestions } from "./eq-suggestions.js";
import { createMasteringQueue } from "./mastering-queue.js";
import { resetMasteringEq } from "./mastering-eq-state.js";
import { wireMasteringChecks, setOption, usesLocalProcessing } from "./mastering-checks.js";

let settings,
    defaults,
    busy = false,
    jobKind = "",
    restoring = false,
    ready = false,
    currentFile,
    analysis,
    analyzedExplicitly = false,
    report,
    referenceFile,
    masterBaseline,
    masterReference,
    masterServerMetadata,
    masterKey = "",
    revision = 0,
    trackRevision = 0,
    referenceRevision = 0,
    jobRevision = 0,
    curveTimer,
    visibility,
    jobFeedback,
    eqSuggestions;
let exportAbort;
const masteringQueue = createMasteringQueue(loadFile);
const player = createPlayerRouter(syncControls, (error) => {
    status(error.message, true);
});
const plots = new Plots(player);
const syncChecks = wireMasteringChecks(player, () => settings, directionChanged);
const setQuickControlsTrackLoaded = wireMasteringQuickControls();
const syncMasteringFeedback = wireMasteringFeedback();
const dspProgress = (value, text) => {
    $("progress").value = value;
    status(text);
    jobFeedback?.refresh();
};
let dsp = new DspClient(dspProgress);
const remoteMastering = new RemoteMastering(dspProgress);
const studio = createStudio({
    getMainAudio: () => player.original,
    pauseMain: () => player.pause(),
    promote: async (file) => {
        if (busy || restoring)
            throw new Error(
                "Wait for the mastering job before sending Studio audio.",
            );
        await loadFile(file);
        if (currentFile !== file)
            throw new Error(
                "The mastering source could not be loaded. Your Studio preview is still available.",
            );
    },
    leave: () => page("overview"),
    onStatus: (text, error) => {
        $("status").textContent = `Studio · ${text}`;
        $("status").classList.toggle("status-error", error);
    },
    onState: syncControls,
});
player.onPlaybackRequest = () => studio.pause();
document.addEventListener("studio-page", (event) => {
    studio.activate(event.detail === "studio-tools");
    if (event.detail !== "studio-tools") {
        $("track-title").textContent = currentFile
            ? currentFile.name.replace(/\.[^.]+$/, "")
            : "Shape your sound.";
        $("session-state").textContent = currentFile
            ? "Track loaded · Analyze or Master to begin"
            : "Your next master starts here";
        status(
            player.original
                ? "Mastering · analyze, prepare a preview and export when ready."
                : "Ready for a mix. Add audio or try the example.",
        );
    }
    syncControls();
});
wireHelp();
const preferences = createUiPreferences();
visibility = wireControlVisibility(preferences, () => ({ settings, defaults }));
wireLearning(preferences);
jobFeedback = wireJobFeedback(() => studio.busy);
wireWorkspaceNavigation();
wireViewportLayout();
serverProcessing.subscribe(syncControls);
syncControls();
function masterSignature() {
    if (!settings) return "";
    const {
        manual_eq,
        eq_output_db,
        eq_hold_loudness,
        dither,
        formats,
        ...auto
    } = settings;
    return JSON.stringify({ ...auto, reference_revision: referenceRevision });
}
function updateOutcome(stale = masterKey !== masterSignature()) {
    syncMasterOutcome({ report, preview: player.analysis, settings, stale, file: currentFile, baseline: masterBaseline });
}
function syncControls() {
    visibility?.refresh();
    eqSuggestions?.sync();
    const locked = busy || restoring;
    const loaded = Boolean(player.original),
        mastered = Boolean(player.master),
        stale = mastered && masterKey !== masterSignature();
    syncChecks({ locked: locked || !ready, remote: serverProcessing.enabled || player.isRemote,
        analysis, report, onError: status });
    document.body.classList.toggle("master-loaded", loaded);
    setQuickControlsTrackLoaded(loaded);
    syncMasteringFeedback({
        analyzed: loaded && Boolean(analysis) && (!mastered || analyzedExplicitly),
        mastered, stale, refining: busy && jobKind === "master",
    });
    updateOutcome(stale);
    for (const id of ["add", "demo", "reference", "clear"])
        $(id).disabled = locked || !ready;
    $("mastering-queue").hidden = !masteringQueue.length;
    const queueCount = `${masteringQueue.length} waiting`;
    if ($("mastering-queue-count").textContent !== queueCount)
        $("mastering-queue-count").textContent = queueCount;
    const nextName = masteringQueue.next ? `Next: ${masteringQueue.next.name}` : "";
    if ($("mastering-queue-next").textContent !== nextName)
        $("mastering-queue-next").textContent = nextName;
    for (const id of ["mastering-open-next", "mastering-skip-next"])
        $(id).disabled = locked || !ready || masteringQueue.loading || !masteringQueue.length;
    $("analyze").disabled = document.body.classList.contains("studio-mode")
        ? studio.busy || !studio.loaded
        : locked || !loaded;
    $("master").disabled = locked || !loaded || serverProcessing.preparing;
    $("export").disabled = locked || !mastered || stale;
    $("save-session").disabled = $("export").disabled;
    $("save-eq").disabled = locked || !ready;
    $("mobile-master").disabled = $("master").disabled;
    $("mobile-export").disabled = $("export").disabled;
    const exportLabel = $("format").value === "mp3" ? "↥ Export MP3" : "↥ Export WAV";
    $("export").textContent = $("mobile-export").textContent = exportLabel;
    $("mobile-master").textContent = mastered
        ? "◇ Re-master"
        : "◇ Master track";
    for (const id of [
        "profile",
        "blend-profile",
        "blend",
        "custom-target",
        "target",
        "ceiling",
        "intensity",
        "safety",
        "gentler",
        "louder",
        "format",
        "dither",
    ])
        $(id).disabled = busy || !ready;
    $("dither").disabled ||= $("format").value === "mp3" || $("format").value === "wav32f";
    $("suggest").disabled = locked || !loaded;
    $("play").disabled = locked || !loaded;
    $("stop").disabled = !loaded;
    $("master-source").disabled = !mastered;
    $("seek").disabled = !loaded;
    $("play").textContent = player.playing ? "Pause" : "Play";
    $("original").classList.toggle("selected", player.source === "original");
    $("master-source").classList.toggle("selected", player.source === "master");
    $("job").hidden = !busy;
    $("master").textContent = mastered ? "◇ Re-master track" : "◇ Master track";
    $("live-state").textContent = mastered
        ? player.playing && player.source === "master"
            ? "● EQ live"
            : "EQ ready · Play B to hear"
        : "Master a track to begin";
    if (document.body.classList.contains("studio-mode")) {
        $("track-title").textContent = studio.label;
        $("session-state").textContent =
            "Studio · preview before exporting";
    } else if (stale)
        $("session-state").textContent =
            "Direction changed · Master again to apply";
    else if (mastered)
        $("session-state").textContent =
            "Master preview ready · Listen, tweak, then export";
    jobFeedback?.refresh();
    serverProcessing.renderMainControls({ locked, remoteSource: player.isRemote, localLimits: player.local.importLimits });
}
async function job(action, kind = "") {
    if (busy || restoring) return;
    const current = ++jobRevision;
    busy = true;
    jobKind = kind;
    changedRecovery();
    $("progress").value = 0;
    syncControls();
    try {
        await action(() => {
            if (current !== jobRevision)
                throw new DOMException("Processing cancelled", "AbortError");
        });
    } catch (error) {
        if (current === jobRevision && error.name !== "AbortError")
            status(error.message || String(error), true);
    } finally {
        if (current === jobRevision) {
            busy = false;
            jobKind = "";
            syncControls();
            changedRecovery();
        }
    }
}
function eqChanged() {
    if (!settings) return;
    visibility?.refresh();
    revision++;
    eqSuggestions?.sync();
    changedRecovery();
    player.updateSettings(settings, revision);
    updateOutcome();
    clearTimeout(curveTimer);
    const version = revision;
    curveTimer = setTimeout(async () => {
        try {
            const curve = await dsp.call("response", {
                settings: JSON.stringify(settings),
                rate: player.ctx?.sampleRate || 48000,
            });
            if (version === revision) plots.curve = curve;
        } catch (error) {
            if (version === revision && error.name !== "AbortError") status(error.message, true);
        }
    }, 45);
    $("eq-output-value").textContent = `${settings.eq_output_db.toFixed(1)} dB`;
    if (player.master)
        status(
            "Live EQ updated. Export resolves whole-track loudness and checks the saved file's peak.",
        );
}
function resetEq(rate) {
    resetMasteringEq(settings, defaults);
    $("hold").checked = settings.eq_hold_loudness;
    $("eq-output").value = settings.eq_output_db;
    plots.curve = new Float32Array(256);
    buildBands(settings, eqChanged, rate);
    eqChanged();
}
function clearMaster() {
    eqSuggestions?.clear();
    player.pause();
    player.master = null;
    player.analysis = null;
    player.source = "original";
    player.delta = 0;
    masterKey = "";
    masterBaseline = null;
    masterReference = null;
    masterServerMetadata = null;
    report = null;
    $("output-section").hidden = true;
    $("insight").textContent = "";
    reportView(null);
    syncControls();
}
async function loadWorker(buffer = player.original, reference = referenceFile) {
    if (buffer?.remote) return;
    const owner = jobRevision;
    const ensureOwner = () => {
        if (owner !== jobRevision)
            throw new DOMException("Processing cancelled", "AbortError");
    };
    const samples = interleave(buffer);
    await dsp.call(
        "load",
        {
            samples,
            rate: buffer.sampleRate,
            channels: buffer.numberOfChannels,
        },
        [samples.buffer],
    );
    ensureOwner();
    if (reference) {
        const decoded = await player.local.decode(reference);
        ensureOwner();
        const samples = interleave(decoded);
        await dsp.call(
            "reference",
            {
                samples,
                rate: decoded.sampleRate,
                channels: decoded.numberOfChannels,
            },
            [samples.buffer],
        );
        ensureOwner();
    }
}
async function loadFile(file) {
    if (!file || busy || restoring) return false;
    let loaded = false;
    studio.pause();
    await job(async (ensureCurrent) => {
        const remote = serverProcessing.enabled;
        const leavingRemote = player.isRemote && !remote;
        status(remote ? "Uploading the original for server processing…" : "Decoding your track locally…");
        const buffer = remote ? await remoteMastering.import(file) : await player.local.decode(file);
        ensureCurrent();
        await loadWorker(buffer, leavingRemote ? null : referenceFile);
        ensureCurrent();
        trackRevision++;
        player.useRemote(remote);
        clearMaster();
        player.setOriginal(buffer);
        setOption(settings, "polarity", "invert_right", false);
        if (remote) {
            player.local.setOriginal(null);
            dsp.cancel();
        }
        if (leavingRemote) {
            referenceFile = null; settings.reference = null; ++referenceRevision;
            $("reference-name").textContent = "Optional. Borrow a finished track’s tonal direction.";
        }
        analysis = null;
        analyzedExplicitly = false;
        currentFile = file;
        plots.setAudio(buffer);
        $("welcome").hidden = true;
        $("measurements").hidden = true;
        $("track-card").hidden = false;
        $("drop").hidden = true;
        $("filename").textContent = file.name;
        $("track-title").textContent = file.name.replace(/\.[^.]+$/, "");
        $("session-state").textContent =
            "Track loaded · Analyze or Master to begin";
        $("filemeta").textContent =
            `${time(Math.round(buffer.duration))} · ${buffer.numberOfChannels === 2 ? "Stereo" : "Mono"} · ${remote ? "server" : "decoded"} ${buffer.sampleRate.toLocaleString()} Hz`;
        resetEq(buffer.sampleRate);
        page("overview");
        status(
            "Track ready. Analyze to inspect the mix, or Master to create a preview.",
        );
        loaded = true;
    }, "import");
    return loaded;
}
async function openNextTrack() {
    if (busy || restoring || !ready || !masteringQueue.next) return;
    if (player.master && !window.confirm("Open the next track and replace this preview? Export first if you want to keep it."))
        return;
    try {
        await masteringQueue.openNext();
    } finally {
        syncControls();
    }
}
async function addMasteringFiles(files) {
    if (busy || restoring || !ready || !files.length) return;
    if (files.length === 1 && !masteringQueue.length) {
        await loadFile(files[0]);
        return;
    }
    masteringQueue.append(files);
    syncControls();
    if (!player.original) await openNextTrack();
    else status("Tracks queued. Finish the current track, then choose Open next track.");
}
async function ensureRemoteSource(ensureCurrent, syncReference = true) {
    if (!serverProcessing.enabled) throw new Error("Turn on Server processing to edit this server project.");
    await remoteMastering.project.connect(); ensureCurrent?.();
    if (remoteMastering.sourceFile !== currentFile || !remoteMastering.project.loaded ||
        !remoteMastering.project.manifest.assets.some(asset => asset.id === remoteMastering.original?.id)) {
        const source = currentFile instanceof Blob ? currentFile : player.original?.remote ? player.original : uploadWav(player.original);
        await remoteMastering.import(source); ensureCurrent?.();
        remoteMastering.sourceFile = currentFile;
    }
    if (syncReference && referenceFile && remoteMastering.referenceFile !== referenceFile) {
        await remoteMastering.reference(referenceFile); ensureCurrent?.();
        remoteMastering.referenceFile = referenceFile;
    }
}
async function analyze() {
    if (document.body.classList.contains("studio-mode"))
        return studio.analyze();
    await job(async (ensureCurrent) => {
        const source = trackRevision;
        if (serverProcessing.enabled || player.isRemote) await ensureRemoteSource(ensureCurrent);
        const result = serverProcessing.enabled || player.isRemote ? await remoteMastering.analyze(settings)
            : await dsp.call("analyze", { settings: JSON.stringify(settings) });
        ensureCurrent();
        if (source !== trackRevision) return;
        analysis = result;
        analyzedExplicitly = true;
        $("steps").hidden = true;
        metrics("input-metrics", result);
        $("measurements").hidden = false;
        $("welcome").hidden = true;
        $("session-state").textContent =
            "Input analyzed · Choose your mastering direction";
        const issues = result.issues
            .filter((i) => i.severity >= 20)
            .sort((a, b) => b.severity - a.severity);
        $("insight").textContent = issues.length
            ? issues
                  .slice(0, 3)
                  .map((i) => i.detail.replace(/[.!?]+$/, ""))
                  .join(". ")
            : "No strong detector warnings. Start with a gentle master, then compare at matched level.";
        status(
            "Analysis complete. These measurements guide choices; your ears make the final call.",
        );
    });
}
async function master() {
    await job(async (ensureCurrent) => {
        player.pause();
        const remote = serverProcessing.enabled;
        if (remote && usesLocalProcessing(settings))
            throw new Error("Polarity repair and adaptive resonance require Local processing. Turn Server processing off or clear these choices before mastering.");
        status(remote ? "Mastering on the server…" : "Mastering locally in the Rust worker…");
        const source = trackRevision,
            key = masterSignature();
        const baseline = structuredClone(settings);
        let result;
        if (remote) {
            await ensureRemoteSource(ensureCurrent);
            ensureCurrent();
            result = await remoteMastering.masterTrack(baseline);
        } else {
            if (player.isRemote) throw new Error("Turn on Server processing to master this server project. Import a local file to work entirely on this device.");
            result = await dsp.call("master", { settings: JSON.stringify(baseline) });
        }
        ensureCurrent();
        if (source !== trackRevision) return;
        const buffer = remote ? result.buffer : toBuffer(
            player.context(),
            result.samples,
            player.original.numberOfChannels,
            player.original.sampleRate,
        );
        report = result.report;
        analysis = report.input;
        analyzedExplicitly = false;
        if (remote && !player.isRemote) {
            player.useRemote(true); player.setOriginal(remoteMastering.original); plots.setAudio(player.original);
            $("filemeta").textContent = `${time(Math.round(player.original.duration))} · server · ${player.original.sampleRate.toLocaleString()} Hz`;
            player.local.setOriginal(null);
            dsp.cancel();
        }
        $("steps").hidden = true;
        player.setMaster(
            buffer,
            result.raw_analysis,
            settings,
            analysis.metrics.integrated_lufs,
            report.output.metrics.integrated_lufs,
        );
        masterKey = key;
        masterBaseline = baseline;
        masterReference = referenceFile;
        // Persist only numeric measurements, never a server credential/job URL.
        masterServerMetadata = null;
        player.select("master");
        metrics("input-metrics", analysis);
        metrics("output-metrics", report.output);
        $("measurements").hidden = false;
        $("welcome").hidden = true;
        $("output-section").hidden = false;
        $("session-state").textContent =
            "Master preview ready · Listen, tweak, then export";
        $("insight").textContent = "";
        reportView(report);
        eqChanged();
        status(
            `Master ready${remote ? " · processed on server" : ""}. Play B, tweak EQ, then Export WAV or MP3.${remote ? " Full-resolution audio stays on the server; download a session ZIP to keep your work." : ""}`,
        );
    }, "master");
}
async function exportAudio(bundle = false) {
    if (busy || restoring) return;
    let controller;
    await job(async (ensureCurrent) => {
        const source = trackRevision,
            version = revision,
            selected = $("format").value,
            snapshot = structuredClone(settings);
        if (!player.master || masterKey !== masterSignature())
            throw new Error("Master your current direction before exporting.");
        const ensureSnapshot = () => {
            ensureCurrent();
            if (source !== trackRevision || version !== revision || masterKey !== masterSignature())
                throw new Error("Settings changed during export. Export again to save your latest settings.");
        };
        if (player.isRemote) {
            const extension = bundle ? "zip" : selected === "mp3" ? "mp3" : "wav";
            const name = `${currentFile.name.replace(/\.[^.]+$/, "")}_master.${extension}`;
            status("Rendering and verifying the full-resolution export on the server…");
            const result = await remoteMastering.export(snapshot, selected, bundle, name);
            ensureSnapshot();
            if (result) { report = result; report.file = currentFile.name; reportView(report); }
            status("Server download started. Your phone saves the file without decoding the full song.");
            return;
        }
        controller = new AbortController();
        exportAbort = controller;
        status("Resolving final EQ and verifying the saved audio…");
        const result = await dsp.call("export", {
            settings: JSON.stringify(snapshot),
            format: selected === "mp3" ? "wav32f" : selected,
        });
        ensureCurrent();
        if (selected === "mp3") {
            const encoded = await verifiedMp3(result.bytes, {
                context: player.context(), client: dsp, ceiling: snapshot.ceiling_dbtp,
                profile: snapshot.profile, signal: controller.signal, onProgress: dspProgress,
            });
            result.bytes = encoded.bytes;
            result.report.output = encoded.analysis;
            result.report.exports = [encoded.metadata];
            result.report.notes.push("Browser MP3 export: decoded saved-file analysis and peak verification. Safety attenuation is applied to the resolved float WAV before encoding; listening volume is excluded. MP3 can include encoder padding.");
        }
        ensureSnapshot();
        const extension = selected === "mp3" ? "mp3" : "wav";
        const bytes = bundle ? await packageSession("mastering", {
            audio: { name: `master.${extension}`, bytes: result.bytes }, report: result.report,
            settings: { ...snapshot, formats: [selected] },
            source: { name: currentFile.name, duration_seconds: player.original.duration,
                sample_rate: player.original.sampleRate, channels: player.original.numberOfChannels },
            reference: referenceFile ? { name: referenceFile.name } : null,
        }, { signal: controller.signal }) : result.bytes;
        ensureSnapshot();
        report = result.report;
        report.file = currentFile.name;
        reportView(report);
        const stem = currentFile.name
            .replace(/\.[^.]+$/, "")
            .replace(/[<>:"/\\|?*\x00-\x1f]/g, "_");
        download(
            bytes,
            bundle ? `${stem}_session.zip` : `${stem}_master_${selected}.${extension}`,
            bundle ? "application/zip" : selected === "mp3" ? "audio/mpeg" : "audio/wav",
        );
        status(
            `${bundle ? "Session ZIP" : extension.toUpperCase()} downloaded · ${report.output.metrics.integrated_lufs.toFixed(1)} LUFS · ${report.output.metrics.true_peak_dbtp.toFixed(2)} dBTP. Your original is unchanged.`,
        );
    });
    if (exportAbort === controller) exportAbort = null;
}
function directionChanged() {
    settings.profile = $("profile").value;
    const amount = Number($("blend").value) / 100;
    if (amount > 0)
        settings.profile += `:${1 - amount}+${$("blend-profile").value}:${amount}`;
    settings.target_lufs = $("custom-target").checked
        ? Number($("target").value)
        : null;
    settings.ceiling_dbtp = Number($("ceiling").value);
    settings.intensity = Number($("intensity").value);
    settings.safety = $("safety").checked;
    $("ceiling-value").textContent = `${settings.ceiling_dbtp.toFixed(1)} dBTP`;
    $("intensity-value").textContent = settings.intensity.toFixed(2);
    $("blend-value").textContent = `${$("blend").value}%`;
    $("target-label").hidden = !$("custom-target").checked;
    syncControls();
    changedRecovery();
    if (player.master)
        status(
            masterKey === masterSignature()
                ? "Master preview ready. Listen, tweak, or export your audio."
                : "Mastering direction changed. Re-master from the original to apply it.",
        );
}
for (const id of ["overview", "eq", "report", "studio-tools"])
    $(`tab-${id}`).onclick = () => page(id);
$("add").onclick = $("drop").onclick = () => $("file").click();
$("file").onchange = () => {
    const files = Array.from($("file").files);
    $("file").value = "";
    void addMasteringFiles(files);
};
$("mastering-open-next").onclick = openNextTrack;
$("mastering-skip-next").onclick = () => {
    masteringQueue.skip();
    syncControls();
};
$("demo").onclick = () =>
    job(async (ensureCurrent) => {
        status("Loading the included example…");
        const response = await fetch("./assets/demo-input.wav");
        if (!response.ok)
            throw new Error("The example track could not be loaded.");
        const file = new File([await response.blob()], "CC0 Example Mix.wav", {
            type: "audio/wav",
        });
        ensureCurrent();
        busy = false;
        await loadFile(file);
    });
$("analyze").onclick = analyze;
$("master").onclick = $("mobile-master").onclick = master;
$("export").onclick = $("mobile-export").onclick = () => exportAudio();
$("save-session").onclick = () => exportAudio(true);
$("save-eq").onclick = () => {
    if (!settings || busy || restoring) return;
    try {
        download(eqProfileJson(settings), "SlimeyBeats.eq.json", "application/json");
        status("EQ preset downloaded. It includes seven bands and loudness/output controls, with no audio.");
    } catch (error) { status(error.message, true); }
};
$("play").onclick = async () => {
    try {
        if (player.playing) player.pause();
        else await player.play();
    } catch (error) {
        player.pause();
        status(error.message, true);
    }
};
$("stop").onclick = () => player.stop();
$("original").onclick = () => player.select("original");
$("master-source").onclick = () => player.select("master");
$("seek").oninput = () => {
    plots.seeking = true;
};
$("seek").onchange = async () => {
    try {
        await player.seek(
            (Number($("seek").value) / 1000) * (player.original?.duration || 0),
        );
    } catch (error) {
        status(error.message, true);
    } finally {
        plots.seeking = false;
    }
};
$("volume").oninput = () => {
    player.volume = Number($("volume").value);
    player.updateGains();
};
$("match").onchange = () => {
    player.match = $("match").checked;
    player.updateGains();
};
$("hold").onchange = () => {
    settings.eq_hold_loudness = $("hold").checked;
    eqChanged();
};
$("eq-output").oninput = () => {
    settings.eq_output_db = Number($("eq-output").value);
    eqChanged();
};
$("reset-eq").onclick = () => {
    if (!settings || busy || restoring) return;
    resetEq(player.original?.sampleRate || 48000);
};
eqSuggestions = wireEqSuggestions({
    button: $("suggest"), note: $("eq-note"),
    details: $("eq-suggestion-details"), explanation: $("eq-suggestion-notes"),
    getContext: () => ({ source: player.master || player.original, original: player.original,
        trackRevision, eqRevision: revision, profile: settings?.profile, mode: settings?.mode }),
    request: async ensureCurrent => {
        if (serverProcessing.enabled || player.isRemote) await ensureRemoteSource(ensureCurrent);
        return serverProcessing.enabled || player.isRemote ? await remoteMastering.suggest(settings)
            : await dsp.call("suggest_detailed", { settings: JSON.stringify(settings) });
    },
    apply: bands => {
        settings.manual_eq = bands;
        buildBands(settings, eqChanged, player.ctx?.sampleRate || 48000);
        eqChanged();
    },
    runJob: job, onStatus: status,
});
for (const id of [
    "profile",
    "blend-profile",
    "blend",
    "custom-target",
    "target",
    "ceiling",
    "intensity",
    "safety",
])
    $(id).oninput = () => {
        if (settings) directionChanged();
    };
for (const [id, mode] of [
    ["gentler", "streaming_safe"],
    ["louder", "loud"],
])
    $(id).onclick = () => {
        if (!settings) return;
        settings.mode = mode;
        $("gentler").classList.toggle("selected", mode === "streaming_safe");
        $("louder").classList.toggle("selected", mode === "loud");
        directionChanged();
    };
$("dither").onchange = () => {
    settings.dither = $("dither").checked;
    changedRecovery();
};
$("format").addEventListener("change", () => { syncControls(); changedRecovery(); });
$("reference").onclick = () => $("reference-file").click();
$("reference-file").onchange = () =>
    job(async (ensureCurrent) => {
        if (!player.original)
            throw new Error("Add your mix before choosing a reference.");
        const file = $("reference-file").files[0];
        if (!file) return;
        if (serverProcessing.enabled || player.isRemote) {
            await ensureRemoteSource(ensureCurrent, false);
            status("Measuring the reference on the server…");
            await remoteMastering.reference(file); ensureCurrent();
            referenceFile = file; ++referenceRevision; settings.reference = "browser-reference";
            $("reference-name").textContent = `Reference: ${file.name} · server`;
            directionChanged(); $("reference-file").value = "";
            status("Reference measured on the server. Master again to use it."); return;
        }
        status("Decoding the reference locally…");
        const buffer = await player.decode(file);
        ensureCurrent();
        const samples = interleave(buffer);
        status(
            "Measuring the reference locally. Long tracks can take a while…",
        );
        await dsp.call(
            "reference",
            {
                samples,
                rate: buffer.sampleRate,
                channels: buffer.numberOfChannels,
            },
            [samples.buffer],
        );
        referenceFile = file;
        referenceRevision++;
        settings.reference = "browser-reference";
        $("reference-name").textContent = `Reference: ${file.name}`;
        directionChanged();
        status(
            "Reference measured locally. Master again to use its tonal direction.",
        );
        $("reference-file").value = "";
    });
$("save-report").onclick = () => {
    if (report)
        download(
            JSON.stringify(report, null, 2),
            `${currentFile.name.replace(/\.[^.]+$/, "")}_master.report.json`,
            "application/json",
        );
};
$("cancel").onclick = async () => {
    exportAbort?.abort();
    restoring = true;
    jobRevision++;
    busy = false;
    dsp.cancel();
    clearMaster();
    trackRevision++;
    status("Processing cancelled. Restoring the original track…");
    try {
        if (player.isRemote || serverProcessing.enabled) await remoteMastering.cancel();
        if (player.original) await loadWorker();
        status(
            "Cancelled. Your original is ready; Master again to create a new preview.",
        );
    } catch (error) {
        status(error.message, true);
    } finally {
        restoring = false;
        syncControls();
    }
};
$("clear").onclick = async () => {
    if (player.isRemote) {
        await job(async () => { status("Removing the temporary server project…"); await remoteMastering.close(); });
        if (remoteMastering.project.id) return;
        player.clear(); player.useRemote(false);
    }
    jobRevision++;
    dsp.cancel();
    trackRevision++;
    player.stop();
    player.original = null;
    player.local.setMonitorMono(false);
    setOption(settings, "polarity", "invert_right", false);
    clearMaster();
    plots.setAudio(null);
    analysis = null;
    analyzedExplicitly = false;
    currentFile = null;
    referenceFile = null;
    settings.reference = null;
    $("reference-name").textContent =
        "Optional. Borrow a finished track’s tonal direction.";
    $("track-card").hidden = true;
    $("drop").hidden = false;
    $("measurements").hidden = true;
    $("welcome").hidden = false;
    $("steps").hidden = false;
    $("track-title").textContent = "Shape your sound.";
    $("session-state").textContent = "Your next master starts here";
    status("Ready for a new track.");
    syncControls();
    changedRecovery();
};
for (const type of ["dragenter", "dragover"])
    document.addEventListener(type, (event) => {
        event.preventDefault();
        document.body.classList.add("dragging");
    });
document.addEventListener("dragleave", (event) => {
    if (!event.relatedTarget) document.body.classList.remove("dragging");
});
document.addEventListener("drop", (event) => {
    event.preventDefault();
    document.body.classList.remove("dragging");
    if (!busy && ready) {
        if (document.body.classList.contains("studio-mode"))
            studio.dropFiles([...event.dataTransfer.files]);
        else void addMasteringFiles(Array.from(event.dataTransfer.files));
    }
});
window.addEventListener("beforeunload", (event) => {
    if (player.original || studio.loaded || masteringQueue.length) {
        event.preventDefault();
        event.returnValue = "";
    }
});
connectRecovery({
    studio: studio.recovery,
    master: {
        get ready() { return ready; },
        get busy() { return busy || restoring; },
        get loaded() { return !!player.original; },
        get preview() { return !!player.master; },
        estimate: () => masterRecoverySize(player, referenceFile, masterReference),
        capture: () => captureMasterRecovery({ player, settings, baseline: masterBaseline, signature: masterKey,
            currentSignature: masterSignature(),
            serverMetadata: masterServerMetadata,
            reference: referenceFile, baselineReference: masterReference, file: currentFile, format: $("format").value }),
        async prepare(value, current) {
            const staged = await prepareMasterRecovery(value, player, current, (value, text) => { if (current()) dspProgress(value, text); });
            let adopted = false;
            return {
                commit() {
                    player.useRemote(false);
                    studio.pause(); player.stop(); dsp.stop(); dsp = staged.client; adopted = true;
                    ++trackRevision; ++referenceRevision; ++jobRevision;
                    settings = staged.settings; referenceFile = staged.reference;
                    currentFile = { name: typeof value.name === "string" ? value.name.slice(0, 200) : "Recovered mix.wav" };
                    clearMaster(); player.setOriginal(staged.source); analysis = null; analyzedExplicitly = false;
                    restoreMasterFields(settings, value.format);
                    if (staged.preview) {
                        report = staged.result.report; analysis = report.input;
                        player.setMaster(staged.preview, staged.result.raw_analysis, settings,
                            report.input.metrics.integrated_lufs, report.output.metrics.integrated_lufs);
                        masterBaseline = staged.baseline;
                        masterReference = value.baselineReference;
                        masterServerMetadata = value.serverMetadata || null;
                        masterKey = rebindMasterSignature(staged.signature, referenceRevision, staged.referenceStale);
                        player.source = "master";
                        metrics("input-metrics", analysis); metrics("output-metrics", report.output); reportView(report);
                    }
                    plots.setAudio(staged.source);
                    $("track-card").hidden = false; $("drop").hidden = true; $("welcome").hidden = true;
                    $("measurements").hidden = !analysis; $("output-section").hidden = !staged.preview;
                    $("filename").textContent = currentFile.name;
                    $("track-title").textContent = currentFile.name.replace(/\.[^.]+$/, "");
                    $("filemeta").textContent = `${time(Math.round(staged.source.duration))} · recovered locally · ${staged.source.sampleRate} Hz`;
                    $("reference-name").textContent = referenceFile ? "Recovered reference retained locally" : "Optional. Borrow a finished track’s tonal direction.";
                    buildBands(settings, eqChanged, staged.source.sampleRate); eqChanged();
                    player.stop(); page("overview"); syncControls();
                },
                dispose() { if (!adopted) staged.client.stop(); },
            };
        },
    },
});
try {
    if (!isSecureContext)
        throw new Error(
            "Open this app over HTTPS or localhost to use private audio processing.",
        );
    const initial = await dsp.call("init");
    player.importLimits = Object.freeze(initial.import_limits);
    serverProcessing.renderMainControls({ localLimits: player.local.importLimits });
    settings = initial.settings;
    defaults = structuredClone(settings);
    for (const id of ["profile", "blend-profile"]) {
        for (const [key, value] of Object.entries(initial.profiles)) {
            const o = document.createElement("option");
            o.value = key;
            o.textContent = value.display_name || key.replaceAll("_", " ");
            $(id).append(o);
        }
        $(id).value = id === "profile" ? "neutral" : "edm";
    }
    $("profile").disabled = false;
    buildBands(settings, eqChanged);
    ready = true;
    $("engine-status").textContent = "RUST · LOCAL";
    document.documentElement.dataset.engineState = "ready";
    status("Your private studio is ready. Add a mix or try the example.");
    syncControls();
    eqChanged();
} catch (error) {
    $("engine-status").textContent = "Engine unavailable";
    document.documentElement.dataset.engineState = "failed";
    status(error.message, true);
    document.dispatchEvent(new Event("engine-unavailable"));
}
