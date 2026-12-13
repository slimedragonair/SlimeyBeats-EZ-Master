"""Check phone navigation against a built site, without scrolling the gain into view for it."""
import argparse
import functools
from pathlib import Path
import threading

from playwright.sync_api import expect, sync_playwright
from verify_studio_browser import Handler, TestServer, fixture

GAIN = '#bands .band.active input[data-parameter="gain"]'
SIZES = [(320, 720), (390, 844), (430, 932)]


def choose(page, name, keyboard=False):
    def activate(selector):
        button = page.locator(selector)
        if keyboard:
            button.press('Enter')
        else:
            button.tap()

    if not page.locator('#page-navigation').evaluate('nav => nav.open'):
        activate('#page-navigation-summary')
    activate('#tab-' + name)
    expect(page.locator('#tab-' + name)).to_have_attribute('aria-current', 'page')
    page.evaluate('() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))')


def check_visible(page, *selectors):
    # Playwright's locator.tap() scrolls before acting. Check bounds and hit targets first.
    layout = page.evaluate('''selectors => {
        const rect = selector => document.querySelector(selector).getBoundingClientRect();
        const player = document.querySelector('.playback');
        const top = rect('#page-navigation').bottom;
        const bottom = player.offsetHeight ? rect('.playback').top : rect('.help-dock').top;
        const missed = {};
        for (const selector of selectors) {
            const element = document.querySelector(selector);
            const r = rect(selector);
            const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            if (!element.contains(hit) || r.top < top || r.bottom > (selector === '#stop' ? innerHeight : bottom))
                missed[selector] = [r.top, r.bottom, hit?.id];
        }
        return {top, bottom, missed, overflow:document.documentElement.scrollWidth - innerWidth};
    }''', list(selectors))
    assert not layout['missed'] and layout['overflow'] <= 1, layout


def check_phone(page, url, files, large):
    page.goto(url, wait_until='domcontentloaded')
    page.locator('#tutorial-decline').tap()
    expect(page.locator('#add')).to_be_enabled(timeout=30000)
    page.locator('#file').set_input_files(files)
    expect(page.locator('#mobile-master')).to_be_enabled(timeout=30000)
    page.locator('#mobile-master').tap()
    expect(page.locator('#mobile-export')).to_be_enabled(timeout=60000)
    if large:
        page.evaluate("document.documentElement.style.fontSize = '200%'")
        page.wait_for_selector('body.large-text')
    page.evaluate('scrollTo(0, 0)')
    page.locator('#play').tap()
    expect(page.locator('#play')).to_have_text('Pause')
    choose(page, 'eq', keyboard=large)
    check_visible(page, '#eq-plot', '.band.active .band-name', GAIN, '#stop')
    gain = page.locator(GAIN)
    if large:
        expect(gain).to_be_focused()
        page.keyboard.press('ArrowRight')
        expect(gain).to_have_value('0.25')
    else:
        check_visible(page, '#band-picker button:last-child')
    page.get_by_role('button', name='Edit band 5, Presence').tap()
    check_visible(page, '.band.active .band-name', GAIN, '#stop')
    expect(gain).to_have_attribute('data-band', '4')
    box = gain.bounding_box()
    position = page.evaluate('scrollY')
    page.mouse.move(box['x'] + box['width'] / 2, box['y'] + box['height'] / 2)
    page.mouse.down()
    page.mouse.move(box['x'] + box['width'] * .75, box['y'] + box['height'] / 2, steps=5)
    clock = page.locator('#clock')
    expect(clock).not_to_have_text(clock.text_content())
    page.mouse.up()
    assert abs(page.evaluate('scrollY') - position) <= 1
    value = gain.input_value()
    assert float(value) > 0
    choose(page, 'report')
    check_visible(page, '#save-report', '#stop')
    page.evaluate('scrollBy(0, 240)')
    report_top = page.locator('#report').bounding_box()['y']
    choose(page, 'eq')
    check_visible(page, GAIN, '#stop')
    expect(gain).to_have_value(value)
    expect(page.locator('#play')).to_have_text('Pause')
    page.locator('#stop').tap()
    expect(page.locator('#play')).to_have_text('Play')
    choose(page, 'report')
    assert abs(page.locator('#report').bounding_box()['y'] - report_top) <= 1
    choose(page, 'studio-tools')
    check_visible(page, '#s-source')
    choose(page, 'overview')
    check_visible(page, '#input-results-heading', '#stop')
    choose(page, 'eq')
    check_visible(page, GAIN, '#stop')
    page.locator('#eq-output').evaluate("input => input.scrollIntoView({block:'center'})")
    choose(page, 'eq')
    check_visible(page, '#eq-plot', GAIN, '#stop')
    expect(gain).to_have_value(value)
    if len(files) == 2:
        expect(page.locator('#mastering-open-next')).to_be_hidden()
        page.locator('#mobile-tracks').tap()
        expect(page.locator('#mastering-queue-next')).to_contain_text(files[1]['name'])
        page.once('dialog', lambda dialog: dialog.accept())
        page.locator('#mastering-open-next').tap()
        expect(page.locator('#filename')).to_have_text(files[1]['name'], timeout=30000)
        expect(page.locator('#mastering-queue')).to_be_hidden()
    else:
        expect(page.locator('#mobile-tracks')).to_be_hidden()


def main(site):
    files = [fixture('first.wav', seconds=8), fixture('second.wav', hz=660)]
    with TestServer(('127.0.0.1', 0), functools.partial(Handler, directory=str(site))) as server, sync_playwright() as p:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        url = f'http://127.0.0.1:{server.server_port}/'
        browser = p.chromium.launch(headless=True, args=['--mute-audio'])
        try:
            for width, height in SIZES:
                for large in (False, True):
                    for count in (1, 2):
                        print(width, height, 'text', 200 if large else 100, 'files', count, flush=True)
                        context = browser.new_context(viewport={'width': width, 'height': height},
                            has_touch=True, is_mobile=True, reduced_motion='reduce' if large else 'no-preference')
                        context.route('**/*', lambda route: route.continue_() if route.request.url.startswith(url) else route.abort())
                        try:
                            check_phone(context.new_page(), url, files[:count], large)
                        finally:
                            context.close()
        finally:
            browser.close()
            server.shutdown()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site', type=Path, required=True)
    main(parser.parse_args().site)
