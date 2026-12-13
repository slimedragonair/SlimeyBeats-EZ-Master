// The existing tab handlers change pages synchronously. Only an explicit selection
// should move the viewport; imports, result links and playback have their own focus.
const phone = matchMedia("(max-width: 680px)");
const pages = document.getElementById("page-navigation");
const tracks = document.getElementById("mobile-tracks");
const picker = document.getElementById("band-picker");
const bands = document.getElementById("bands");
const offsets = new Map();
const gap = 8;
const inset = () => pages.offsetHeight + gap;
const currentPane = () => document.querySelector(".studio > .page:not([hidden])");

function expandQueue(open) {
    tracks.setAttribute("aria-expanded", String(open));
    tracks.textContent = open ? "Hide queue" : "Show queue";
}
tracks.onclick = () => expandQueue(tracks.getAttribute("aria-expanded") !== "true");

function layout() {
    offsets.clear();
    // Keep keyboard order and the visible editor together. Reuse the bound inputs.
    const focused = document.activeElement;
    if (phone.matches) document.querySelector("#eq .eq-actions").before(bands, picker);
    else document.querySelector("#eq .output-control").before(picker, bands);
    if (bands.contains(focused) || picker.contains(focused)) focused.focus({ preventScroll: true });
}
phone.addEventListener("change", layout);
document.addEventListener("interface-layout", () => offsets.clear());
if (phone.matches) layout();
new MutationObserver(() => offsets.clear()).observe(document.getElementById("filename"), { childList: true });
new ResizeObserver(() => {
    if (phone.matches) document.documentElement.style.setProperty("--mobile-pages-height", `${inset()}px`);
}).observe(pages);

function revealEditor(keyboard) {
    const gain = bands.querySelector(".active [data-parameter=gain]");
    if (!gain) {
        document.getElementById("eq").scrollIntoView({ block: "start", behavior: "instant" });
        return;
    }
    const dock = document.querySelector(".playback").getBoundingClientRect();
    const bottom = dock.height ? dock.top : document.querySelector(".help-dock").getBoundingClientRect().top;
    const room = bottom - inset() - gap;
    // Prefer the full pane, then the graph and picker. Even at large text, keep
    // the selected band's name and actual gain input clear of the dock.
    let top = document.getElementById("eq").getBoundingClientRect().top;
    if (picker.getBoundingClientRect().bottom - top > room)
        top = document.getElementById("eq-plot").getBoundingClientRect().top;
    top = Math.max(top, gain.getBoundingClientRect().bottom - room);
    if (keyboard) gain.focus({ preventScroll: true });
    window.scrollBy({ top: top - inset(), behavior: "instant" });
}

picker.addEventListener("click", (event) => {
    if (phone.matches && event.target.closest("button")) revealEditor(event.detail === 0);
});

pages.addEventListener("click", (event) => {
    const tab = event.target.closest(".tabs button");
    if (!phone.matches || !tab) return;
    const pane = currentPane();
    if (tab.hasAttribute("aria-current")) {
        offsets.delete(pane.id);
        return;
    }
    const box = pane.getBoundingClientRect();
    // Ignore settings and playback details outside the outgoing pane.
    if (box.bottom > inset()) offsets.set(pane.id, Math.max(0, inset() - box.top));
}, true);

pages.addEventListener("click", (event) => {
    const tab = event.target.closest(".tabs button[aria-current]");
    if (!phone.matches || !tab) return;
    expandQueue(false);
    const pane = currentPane();
    const box = pane.getBoundingClientRect();
    const saved = offsets.get(pane.id) ?? 0;
    const offset = saved < box.height ? saved : 0;
    if (pane.id === "eq" && (!offset || event.detail === 0)) return revealEditor(event.detail === 0);
    window.scrollBy({ top: box.top + offset - inset(), behavior: "instant" });
});
