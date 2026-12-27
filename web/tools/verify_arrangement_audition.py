import argparse
import functools
import hashlib
import http.server
import json
from pathlib import Path
import threading

import numpy as np
from playwright.sync_api import expect, sync_playwright

class Handler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def translate_path(self, path):
        if path == '/__arrangement_capture.js':
            return str(Path(__file__).with_name('studio_capture_processor.js'))
        return super().translate_path(path)


def verify(browser, base, args, width):
    context = browser.new_context(viewport={'width': width, 'height': 820}, has_touch=width < 700)
    page = context.new_page()
    page.route('**/*', lambda route: route.continue_() if route.request.url.startswith(base) else route.abort())
    page.add_init_script(path=str(Path(__file__).with_name('arrangement_audio_audit.js')))
    a = lambda name: page.locator(f'[data-arr="{name}"]')
    def count_waveforms():
        page.wait_for_function('''() => arrangementAudit.waveformsCompleted &&
            arrangementAudit.waveformsCompleted === arrangementAudit.actions.filter(action => action === "waveform").length''')
        return page.evaluate('()=>arrangementAudit.waveformsCompleted')
    def verify_snap():
        a('move-clip').click()
        a('move-start').fill('0.12')
        a('move-snap').click()
        expect(a('move-start')).to_have_value('0')
        a('move-cancel').click()
    def capture():
        page.evaluate('()=>arrangementAudit.reset(42000,{freshPlayback:true})')
        page.wait_for_function('()=>arrangementAudit.frames>=42000', timeout=12000)
        evidence = page.evaluate('()=>arrangementAudit.captureEvidence()')
        return np.asarray(evidence['pcm'], dtype=np.float64), evidence
    def rms(signal):
        return 20 * np.log10(np.sqrt(np.mean(signal * signal)))
    page.goto(base, wait_until='networkidle')
    expect(page.locator('#engine-status')).to_have_text('RUST · LOCAL', timeout=30000)
    if page.locator('#tutorial-decline').is_visible():
        page.locator('#tutorial-decline').click()
    page.locator('#tab-studio-tools').click()
    page.locator('#s-arrange-entry').click()
    a('files').set_input_files([str(path) for path in args.sources])
    expect(a('import-parts').locator('input')).to_have_count(len(args.sources))
    a('import-commit').click()
    expect(a('import-review')).to_be_hidden(timeout=30000)
    expect(a('add-files')).to_be_enabled(timeout=30000)
    assert page.evaluate('()=>arrangementAudit.latest.arrangement.lanes.length') == len(args.sources)
    verify_snap()
    a('audition-range').locator('summary').click()
    a('audition-start').fill('30')
    a('audition-end').fill('32')
    try:
        a('audition-set').click()
    except Exception as failure:
        raise AssertionError({
            'width': width, 'status': a('status').text_content(),
            'audition': a('audition-status').text_content(),
            'adapter': page.evaluate('()=>({revision:arrangementAudit.latest?.revision,preview:arrangementAudit.latest?.preview,failures:arrangementAudit.failures.slice(-5)})'),
        }) from failure
    expect(a('selection')).to_contain_text('30–32 s')
    a('loop-selection').click()
    expect(a('loop-selection')).to_have_attribute('aria-pressed', 'true')
    page.locator('#s-play').click()
    expect(page.locator('#s-play')).to_have_text('Pause')
    page.evaluate('()=>arrangementAudit.attach()')
    page.wait_for_function('''()=>{const history=arrangementAudit.sourceClock;
        return history.some((point,index)=>index>0 && point.generation===history[index-1].generation &&
            point.frame<history[index-1].frame && point.underrun_frames===0)}''', timeout=12000)
    page.locator('#s-stop').click()
    expect(page.locator('#s-play')).to_have_text('Play')
    a('lane-inspector').locator('summary').click()
    a('lane-gain').fill('-6')
    waveforms_before_gain = count_waveforms()
    a('lane-update').click()
    expect(a('add-files')).to_be_enabled(timeout=30000)
    waveforms_for_gain = count_waveforms() - waveforms_before_gain
    if not args.measure_baseline:
        assert waveforms_for_gain == 0, {'width': width, 'new_waveforms': waveforms_for_gain}
    snapshot = page.evaluate('()=>arrangementAudit.latest')
    a('match-compare').click()
    expect(a('match-compare')).to_have_attribute('aria-pressed', 'true', timeout=30000)
    expect(a('audition-status')).to_contain_text('Matched over 30.00–32.00')
    expect(page.locator('#s-play')).to_have_text('Play')
    page.locator('#s-before').click()
    expect(page.locator('#s-before')).to_have_class('selected')
    page.locator('#s-play').click()
    expect(page.locator('#s-play')).to_have_text('Pause')
    before, before_notes = capture()
    page.locator('#s-after').click()
    expect(page.locator('#s-after')).to_have_class('selected')
    expect(page.locator('#s-play')).to_have_text('Pause')
    after, after_notes = capture()
    assert np.isfinite(before).all() and np.isfinite(after).all()
    assert min(rms(before), rms(after)) > -55
    assert max(row['underrun_frames'] for row in before_notes['source_clock'] + after_notes['source_clock']) == 0
    page.locator('#s-stop').click()
    expect(page.locator('#s-play')).to_have_text('Play')
    assert page.evaluate('()=>arrangementAudit.latest') == snapshot
    if len(args.sources) == 1:
        # Measure two matching starts of the same loop for an actual PCM parity check.
        side_levels = []
        for side in ['before', 'after']:
            page.locator('#s-' + side).click()
            page.locator('#s-play').click()
            expect(page.locator('#s-play')).to_have_text('Pause')
            signal, details = capture()
            side_levels.append(float(rms(signal[:, -23000:])))
            page.locator('#s-stop').click()
        assert abs(side_levels[0] - side_levels[1]) < .5, side_levels
    else:
        side_levels = []
    a('undo').click()
    expect(a('match-compare')).to_have_attribute('aria-pressed', 'false', timeout=30000)
    expect(a('loop-selection')).to_have_attribute('aria-pressed', 'true')
    page.locator('#s-play').click()
    expect(page.locator('#s-play')).to_have_text('Pause')
    a('lane-gain').fill('-3')
    a('lane-update').click()
    expect(a('add-files')).to_be_enabled(timeout=30000)
    try:
        expect(page.locator('#s-play')).to_have_text('Pause')
        capture()
    except Exception as failure:
        raise AssertionError({
            'width': width, 'status': a('status').text_content(),
            'transport_error': page.locator('#s-status').text_content(),
            'adapter': page.evaluate('()=>({actions:arrangementAudit.actions.slice(-20),failures:arrangementAudit.failures.slice(-5)})'),
        }) from failure
    page.locator('#s-stop').click()
    a('audition-use-clip').click()
    assert page.evaluate('()=>document.documentElement.scrollWidth <= document.documentElement.clientWidth')
    if not args.measure_baseline:
        loop, match, lanes = [a(name).bounding_box() for name in ['loop-selection', 'match-compare', 'lanes']]
        assert loop['y'] + loop['height'] <= lanes['y'] and match['y'] + match['height'] <= lanes['y']
        if width < 700:
            assert loop['height'] >= 44 and loop['height'] == match['height']
            assert loop['x'] + loop['width'] <= match['x']
        expect(a('audition-status')).to_contain_text('Toggle Loop to use the new range.')
    a('loop-selection').scroll_into_view_if_needed()
    page.screenshot(path=args.out / f'{width}-controls.png')
    assert not [value for value in page.evaluate('()=>arrangementAudit.failures') if value['action'] != 'playback-info']
    context.close()
    return dict(width=width, tracks=len(args.sources), snap_draft_verified=True,
                crossed_loop_boundary=True, comparison_during_playback=True,
                matched_restart_rms_db=side_levels, undo_clears_match=True, waveforms_for_gain_edit=waveforms_for_gain)


def main():
    p = argparse.ArgumentParser(description='Private Runecore/browser audition; sources are never uploaded or copied into the repo.')
    p.add_argument('--site', type=Path, required=True)
    p.add_argument('--out', type=Path, required=True)
    p.add_argument('--sources', type=Path, nargs='+', required=True)
    p.add_argument('--browser', choices=['chromium', 'firefox', 'webkit'], default='chromium')
    p.add_argument('--measure-baseline', action='store_true', help='Measure an older build without requiring waveform reuse or new layout.')
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    original = {path: hashlib.sha256(path.read_bytes()).digest() for path in args.sources}
    with http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Handler, directory=str(args.site))) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as pw:
                browser = getattr(pw, args.browser).launch(headless=True)
                checks = [verify(browser, f'http://127.0.0.1:{server.server_port}/', args, width) for width in [320, 390, 1100]]
                result = dict(engine=browser.version, checks=checks)
                browser.close()
        finally:
            server.shutdown()
            thread.join()
    assert all(hashlib.sha256(path.read_bytes()).digest() == value for path,value in original.items())
    result['source_bytes_unchanged'] = True
    print(json.dumps(result, indent=2))
    (args.out/'results.json').write_text(json.dumps(result, indent=2), encoding='utf-8')


if __name__ == '__main__':
    main()
