// Keep pending File handles only. The mastering workspace owns the one active track.
export function createMasteringQueue(load) {
    const pending = [];
    let loading = false;
    return {
        get next() { return pending[0]; },
        get length() { return pending.length; },
        get loading() { return loading; },
        append(files) { for (const file of files) pending.push(file); },
        skip() { if (!loading) pending.shift(); },
        async openNext() {
            if (loading || !pending.length) return false;
            loading = true;
            try {
                if (!await load(pending[0])) return false;
                pending.shift();
                return true;
            } finally {
                loading = false;
            }
        },
    };
}
