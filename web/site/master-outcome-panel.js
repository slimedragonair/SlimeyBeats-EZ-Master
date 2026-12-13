import { masterOutcome } from "./master-outcome.js";
import { sourceRate } from "./master-source-rate.js";

function element(tag, text) {
    const node = document.createElement(tag);
    if (text) node.textContent = text;
    return node;
}

function panel(id, expanded) {
    const section = element("section");
    section.id = id;
    section.className = "master-outcome";
    section.setAttribute("aria-label", "Master outcome");
    const message = element("strong");
    const details = element("details");
    details.open = expanded;
    const rows = element("dl");
    details.append(element("summary", "Preview levels & delivery"), rows);
    section.append(message, details);
    return { section, message, rows };
}

function mount() {
    const style = element("link");
    style.rel = "stylesheet";
    const url = new URL("./master-outcome.css", import.meta.url);
    url.search = new URL(import.meta.url).search;
    style.href = url.href;
    document.head.append(style);
    const overview = panel("master-outcome", false);
    const report = panel("report-outcome", true);
    const previous = document.querySelector("#output-section > p.small");
    if (previous) previous.replaceWith(overview.section);
    else document.getElementById("output-metrics").before(overview.section);
    document.getElementById("report-content").before(report.section);
    return [overview, report];
}

let panels, current, fileRate, rendered;

function render() {
    const result = masterOutcome({ ...current, fileRate });
    const state = document.getElementById("output-results-state");
    const label = current.stale ? "Previous master" : result.live ? "Before live EQ" : "Ready to audition";
    if (state.textContent !== label) state.textContent = label;
    const key = JSON.stringify(result);
    if (key === rendered) return;
    rendered = key;
    for (const { section, message, rows } of panels) {
        section.hidden = false;
        section.toggleAttribute("data-warning", result.warning);
        message.textContent = result.summary;
        rows.replaceChildren(...result.rows.flatMap(([label, value]) =>
            [element("dt", label), element("dd", value)]));
    }
}

export function syncMasterOutcome(state) {
    if (!state.report || !state.preview) {
        if (current) for (const { section } of panels) section.hidden = true;
        current = rendered = fileRate = null;
        return;
    }
    panels ??= mount();
    const changed = state.file !== current?.file;
    current = state;
    if (changed) {
        fileRate = null;
        // Header I/O must neither block mastering nor update a replacement track.
        sourceRate(state.file).catch(() => null).then(rate => {
            if (!current || current.file !== state.file) return;
            fileRate = rate;
            render();
        });
    }
    render();
}
