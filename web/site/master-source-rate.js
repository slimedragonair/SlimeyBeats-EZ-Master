// Web Audio reports the decoded rate, which can differ from the original file.
// Read a bounded header only; a recovered buffer may have no file at all.
import { readMp3Timing } from "./audio/mp3-gapless.js";

export async function sourceRate(file) {
    if (!(file instanceof Blob)) return null;
    const header = await file.slice(0, 65536).arrayBuffer();
    const view = new DataView(header);
    const tag = offset => String.fromCharCode(...new Uint8Array(header, offset, 4));
    if (header.byteLength < 18) return null;
    if (tag(0) === "RIFF" && tag(8) === "WAVE") {
        const end = Math.min(view.getUint32(4, true) + 8, header.byteLength);
        for (let offset = 12; offset + 8 <= end;) {
            const size = view.getUint32(offset + 4, true);
            if (offset + 8 + size > end) break;
            if (tag(offset) === "fmt " && size >= 16)
                return view.getUint32(offset + 12, true) || null;
            offset += 8 + size + (size & 1);
        }
        return null;
    }
    if (tag(0) === "fLaC" && header.byteLength >= 42 &&
        (view.getUint32(4) & 0x7fffffff) === 34)
        return (view.getUint32(18) >>> 12) || null;
    return readMp3Timing(header)?.rate ?? null;
}
