"""Exercise local stereo, revision guards and recovery against a built web app."""
import argparse
import array
import functools
import io
import math
from pathlib import Path
import threading
import wave

from playwright.sync_api import expect, sync_playwright
from verify_recovery_browser import audio_export, open_recovery, ready
from verify_studio_browser import Handler, TestServer, fixture


def reversed_copy():
    buf = io.BytesIO()
    pcm = array.array('h')
    for i in range(48000):
        sample = round(4800 * math.sin(math.tau * 440 * i / 48000))
        pcm.extend((sample, -sample))
    with wave.open(buf, 'wb') as wav:
        wav.setparams((2, 2, 48000, 0, 'NONE', 'not compressed'))
        wav.writeframes(pcm.tobytes())
    return {'name': 'reversed.wav', 'mimeType': 'audio/wav', 'buffer': buf.getvalue()}


def preview(page):
    page.locator('#master').click()
    expect(page.locator('#export')).to_be_enabled(timeout=60000)


def backup(page, path):
    open_recovery(page)
    with page.expect_download() as saved:
        page.locator('#recovery-download').click()
    saved.value.save_as(str(path))
    page.locator('#recovery-close').click()


def restore(page, path):
    page.reload(wait_until='networkidle')
    ready(page)
    open_recovery(page)
    page.locator('#recovery-file').set_input_files(path)
    expect(page.locator('#filename')).to_have_text('reversed.wav', timeout=30000)
    page.locator('#recovery-close').click()
    expect(page.locator('#export')).to_be_enabled()


def checks(page, out, legacy):
    page.locator('#file').set_input_files(reversed_copy())
    preview(page)
    original = audio_export(page, out/'original.wav')
    checkpoint = out/'stereo.sbrecovery'
    if legacy:
        backup(page, checkpoint)
        return original
    monitor = page.locator('#listen-mono')
    flip = page.locator('#invert-right')
    expect(page.locator('#stereo-evidence')).to_contain_text('cancellation in mono')
    monitor.check()
    assert audio_export(page, out/'monitor.wav') == original
    flip.check()
    expect(page.locator('#export')).to_be_disabled()
    preview(page)
    fixed = audio_export(page, out/'fixed.wav')
    assert fixed != original
    backup(page, checkpoint)
    restore(page, checkpoint)
    expect(monitor).not_to_be_checked()
    expect(flip).to_be_checked()
    assert audio_export(page, out/'restored.wav') == fixed
    page.locator('#adaptive-resonance').check()
    expect(page.locator('#export')).to_be_disabled()
    preview(page)
    page.locator('#file').set_input_files(fixture('new.wav'))
    expect(page.locator('#filename')).to_have_text('new.wav')
    expect(flip).not_to_be_checked()
    expect(page.locator('#adaptive-resonance')).to_be_checked()


def run(browser, folder, out, legacy=False, previous=None):
    with TestServer(('127.0.0.1', 0), functools.partial(Handler, directory=str(folder))) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        root = f'http://127.0.0.1:{server.server_port}/'
        page = browser.new_page(viewport={'width': 1480, 'height': 1000})
        page.route('**/*', lambda route: route.continue_() if route.request.url.startswith(root) else route.abort())
        page.add_init_script("""localStorage.setItem('slimeybeats.interface-preferences',
            JSON.stringify({version:1,advanced:true,tutorial:'declined',step:0}))""")
        try:
            page.goto(root, wait_until='networkidle')
            ready(page)
            if previous is not None:
                restore(page, out/'stereo.sbrecovery')
                assert audio_export(page, out/'migrated.wav') == previous
                expect(page.locator('#invert-right')).not_to_be_checked()
                page.reload(wait_until='networkidle')
                ready(page)
                print('Prior build recovery: exact decoded delivery bytes', flush=True)
            return checks(page, out, legacy)
        finally:
            page.close()
            server.shutdown()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site', type=Path, required=True)
    parser.add_argument('--previous-site', type=Path)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True, args=['--mute-audio'])
        old = run(browser, args.previous_site, args.out, legacy=True) if args.previous_site else None
        run(browser, args.site, args.out, previous=old)
        browser.close()
        print('Stereo monitor, repair, stale preview guards, recovery and new-track reset passed.')
