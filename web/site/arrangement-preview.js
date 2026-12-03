import { ARRANGEMENT_BLOCK_FRAMES as BLOCK, arrangementQueueBlocks } from "./audio/arrangement-buffer.js";

// A persistent transport facade. The normal worker owns every DSP operation;
// the worklet only drains bounded, transferable PCM blocks.
export function createArrangementPreview(client, { beforePlay = () => {}, onError = () => {} } = {}) {
    let context, node, gain, layout, info, snapshot, playing = false, side = "after", frame = 0;
    let generation = 0, operation = 0, queued = 0, head = 0, exhausted = false, pumping = null, disposed = false;
    let clockTime = 0, clockFrame = 0, volume = 0.7, ready, loop = null, match = null, busyMatch = false;
    const listeners = new Set(), recycled = [];
    const limit = () => info?.frames ?? 0;
    const activeLoop = () => loop && loop.end_frame <= limit() ? loop : null;
    const loopStart = (at, range = activeLoop()) => {
        return range && (at < range.start_frame || at >= range.end_frame) ? range.start_frame : at;
    };
    const listeningGain = () => volume * (match?.[side === "before" ? "before_gain" : "after_gain"] ?? 1);
    function updateGain() { if (gain) gain.gain.setTargetAtTime(listeningGain(), context.currentTime, .005); }
    const queueLimit = () => arrangementQueueBlocks(layout.sample_rate);
    const error = value => { playing = false; node?.port.postMessage({ kind: "run", generation, running: false }); emit(value); onError(value); };
    function positionFrame() {
        if (!playing || !context) return frame;
        const cursor = Math.max(frame, clockFrame + Math.floor((context.currentTime - clockTime) * layout.sample_rate));
        return activeLoop() ? Math.min(activeLoop().end_frame, cursor) : Math.min(limit(), head, cursor);
    }
    function emit(failure) {
        const state = { identity: snapshot?.preview.identity, prepared_revision: info?.prepared_revision,
            playing, side, position_frame: positionFrame(), duration_frames: snapshot?.preview.frames ?? 0,
            side_duration_frames: limit(), ...(failure ? { error: failure.message || String(failure) } : {}) };
        for (const listener of listeners) listener(state);
    }
    async function audio() {
        if (ready) return ready;
        ready = (async () => {
            const Constructor = globalThis.AudioContext || globalThis.webkitAudioContext;
            if (!Constructor || !globalThis.AudioWorkletNode) throw new Error("Arrangement playback requires Web Audio and AudioWorklet");
            context = new Constructor({ sampleRate: layout.sample_rate });
            if (context.sampleRate !== layout.sample_rate) {
                await context.close(); context = null;
                throw new Error("This device cannot play the project sample rate. Conform the project explicitly before playback.");
            }
            await context.audioWorklet.addModule(new URL("./audio/arrangement-sink.js", import.meta.url));
            node = new AudioWorkletNode(context, "arrangement-sink", { numberOfInputs: 0, numberOfOutputs: 1, outputChannelCount: [layout.channels], processorOptions: { queueBlocks: queueLimit() } });
            gain = context.createGain(); gain.gain.value = listeningGain();
            node.connect(gain); gain.connect(context.destination);
            node.port.onmessage = ({ data: m }) => {
                if (m.generation !== generation) return;
                if (Number.isSafeInteger(m.frame)) { frame = m.frame; clockFrame = frame; clockTime = context.currentTime; }
                if (m.kind === "consumed") {
                    queued = Math.max(0, queued - 1); recycled.push(m.buffer);
                    if (playing && !exhausted) void pump().catch(error);
                } else if (m.kind === "ended") { playing = false; frame = limit(); emit(); }
            };
            context.addEventListener("statechange", () => {
                if (["suspended", "interrupted"].includes(context.state) && playing) facade.pause();
            });
            reset(frame);
        })().catch(value => { ready = null; throw value; });
        return ready;
    }
    function reset(nextFrame) {
        generation++; queued = 0; exhausted = false; frame = nextFrame; head = nextFrame;
        clockFrame = frame; clockTime = context?.currentTime || 0;
        node?.port.postMessage({ kind: "reset", generation, frame });
    }
    async function pump() {
        if (pumping) { await pumping; if (queued < queueLimit() && !exhausted && playing) return pump(); return; }
        const token = generation;
        const revision = snapshot.revision;
        const work = (async () => {
            while (!disposed && token === generation && queued < queueLimit() && !exhausted) {
                const range = activeLoop();
                if (range && head >= range.end_frame) {
                    const wrapped = await client.request("loop-wrap", { expectedRevision: revision, side, frame: range.start_frame });
                    // An accepted edit invalidates old wrap work. Adoption below
                    // primes a fresh generation instead of auditioning mixed revisions.
                    if (!wrapped) { exhausted = true; return; }
                    if (token !== generation || disposed || revision !== snapshot.revision) return;
                    head = range.start_frame;
                }
                const firstFrame = head;
                const frames = range ? Math.min(BLOCK, range.end_frame - head) : BLOCK;
                const buffer = recycled.pop();
                const block = await client.request("render-block", { buffer, frames }, { transfer: buffer ? [buffer] : [] });
                if (token !== generation || disposed || (range && revision !== snapshot.revision)) { recycled.push(block.buffer); return; }
                const count = Math.min(block.frames, Math.max(0, limit() - head));
                if (range && count !== frames) throw new Error("The selected loop was not fully prepared.");
                const final = !range && (head + count >= limit() || count < BLOCK);
                head += count; exhausted = final;
                if (!count) { recycled.push(block.buffer); if (!queued) { playing = false; frame = limit(); emit(); } break; }
                queued++;
                node.port.postMessage({ kind: "block", generation: token, buffer: block.buffer,
                    firstFrame, frames: count, channels: layout.channels, final }, [block.buffer]);
            }
        })();
        pumping = work;
        try { await work; } finally { if (pumping === work) pumping = null; }
    }
    async function prepare(frameValue, sideValue, token) {
        // Await an outstanding block before changing the engine's playback head.
        if (pumping) await pumping;
        const next = await client.request("prepare", { expectedRevision: snapshot.revision, side: sideValue, frame: frameValue });
        if (token !== operation || disposed) return false;
        info = next; side = sideValue; updateGain(); reset(next.position_frame); return true;
    }
    async function startBuffered(token) {
        await pump();
        if (token !== operation || disposed || !queued) return;
        playing = true; clockTime = context.currentTime; clockFrame = frame;
        node.port.postMessage({ kind: "run", generation, running: true }); emit();
    }
    const facade = {
        kind: "arrangement",
        get identity() { return snapshot?.preview.identity; },
        get before_identity() { return snapshot ? `${snapshot.epoch}:${snapshot.revision}:before` : null; },
        get after_identity() { return snapshot?.preview.identity; },
        get max_buffered_frames() { return layout ? queueLimit() * BLOCK : 0; },
        get sample_rate() { return layout?.sample_rate; }, get channels() { return layout?.channels; },
        get duration_frames() { return snapshot?.preview.frames || 0; },
        get side_duration_frames() { return limit(); },
        get playing() { return playing; }, get side() { return side; },
        get loop() { return loop; },
        get match() { return match; },
        position() { return positionFrame() / (layout?.sample_rate || 1); }, positionFrame,
        async play() {
            if (disposed || playing || busyMatch || !limit()) return;
            const token = ++operation;
            await beforePlay(); await audio(); await context.resume();
            if (token !== operation || disposed) return;
            const next = loopStart(frame >= limit() ? 0 : frame);
            if (!await prepare(next, side, token)) return;
            await startBuffered(token);
        },
        pause() {
            operation++; frame = positionFrame(); playing = false;
            node?.port.postMessage({ kind: "run", generation, running: false }); emit();
        },
        stop() { operation++; playing = false; reset(0); emit(); },
        async setLoop(range) {
            if (range && (!Number.isSafeInteger(range.start_frame) || !Number.isSafeInteger(range.end_frame)
                || range.start_frame < 0 || range.end_frame - range.start_frame < layout.sample_rate * .1
                || range.end_frame > limit() || range.end_frame > facade.duration_frames))
                throw new Error("Choose at least 0.1 seconds inside the active preview.");
            if (loop?.start_frame === range?.start_frame && loop?.end_frame === range?.end_frame) return;
            const resume = playing, at = positionFrame();
            const previous = loop;
            facade.pause(); loop = range;
            const token = ++operation;
            try {
                if (await prepare(resume ? loopStart(at) : at, side, token) && resume) await startBuffered(token);
            } catch (failure) {
                if (token === operation) loop = previous;
                throw failure;
            } finally { emit(); }
        },
        async measureMatch(selection, expectedRevision, signal) {
            const resume = playing, at = positionFrame();
            facade.pause(); const token = ++operation; busyMatch = true;
            try {
                const value = await client.request("audition-match", { selection, expectedRevision }, { signal });
                signal?.throwIfAborted();
                if (token !== operation || disposed || snapshot.revision !== expectedRevision) return null;
                if (![value?.before_gain, value?.after_gain].every(gain => Number.isFinite(gain) && gain > 0 && gain <= 1))
                    throw new Error("The loudness comparison was not valid.");
                match = value; updateGain(); return value;
            } finally {
                busyMatch = false;
                if (resume && token === operation && !disposed && await prepare(loopStart(at), side, token)) await startBuffered(token);
                emit();
            }
        },
        clearMatch() { match = null; updateGain(); },
        async seek(seconds) {
            if (!Number.isFinite(seconds)) throw new Error("Seek time must be finite");
            return facade.seekFrame(Math.round(seconds * layout.sample_rate));
        },
        async seekFrame(value) {
            if (!Number.isSafeInteger(value) || value < 0) throw new Error("Seek requires a nonnegative project frame");
            const resume = playing; facade.pause(); const token = ++operation;
            const at = Math.min(value, limit());
            reset(resume ? loopStart(at) : at);
            if (!await prepare(frame, side, token)) return;
            emit(); if (resume) await facade.play();
        },
        async choose(value) {
            if (!["before", "after"].includes(value)) throw new Error("Choose before or after");
            const resume = playing, next = positionFrame(); facade.pause(); const token = ++operation;
            const selected = await client.request("prepare", { expectedRevision: snapshot.revision, side: value, frame: 0 });
            if (token !== operation || disposed) return;
            info = selected;
            const at = Math.min(next, selected.frames);
            if (await prepare(resume ? loopStart(at) : at, value, token)) {
                emit(); if (resume && token === operation) await facade.play();
            }
        },
        setVolume(value) {
            if (!Number.isFinite(value) || value < 0 || value > 2) throw new Error("Listening volume must be between 0 and 2");
            volume = value; updateGain();
        },
        subscribe(listener) { listeners.add(listener); return () => listeners.delete(listener); },
        clear() {
            if (disposed) return;
            facade.stop(); disposed = true; listeners.clear(); node?.disconnect(); gain?.disconnect();
            void context?.close().catch(() => {});
        },
    };
    return {
        facade,
        async adopt(value, { signal } = {}) {
            if (signal?.aborted) throw new DOMException("Cancelled", "AbortError");
            if (disposed) throw new Error("Arrangement transport was cleared");
            const changed = snapshot?.revision !== value.revision;
            const wasLooping = !!loop;
            const at = Math.min(positionFrame(), value.preview.frames);
            const resume = playing;
            // Stop requests from the outgoing loop before the worker prepares
            // the new revision. Otherwise its wrapped head can replace the
            // new seek, or a short old block can end the new playback.
            if (changed && wasLooping) { playing = false; reset(at); }
            if (changed) facade.clearMatch();
            snapshot = value;
            layout = { sample_rate: value.arrangement.sample_rate, channels: value.arrangement.channels };
            if (loop?.end_frame > value.preview.frames) loop = null;
            const current = await client.request("playback-info").catch(() => null);
            if (current?.prepared_revision === value.revision && !(changed && wasLooping)) {
                info = current; side = current.side; updateGain(); emit(); return facade;
            }
            const token = ++operation;
            const nextFrame = resume ? loopStart(at, loop) : at;
            if (pumping) await pumping;
            const next = await client.request("prepare", { expectedRevision: value.revision, side: "after", frame: nextFrame });
            if (token !== operation || signal?.aborted) throw new DOMException("Superseded", "AbortError");
            info = next; side = "after"; updateGain();
            // Structural edits replace queue geometry atomically. Live faders
            // and fixed-scope EQ use the already-prepared branch above and
            // retain the running engine and queue without any seek/render.
            playing = false; reset(nextFrame);
            if (resume) await startBuffered(token);
            emit(); return facade;
        },
    };
}
