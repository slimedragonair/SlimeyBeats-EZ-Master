"""Focused track-picker and move checks for the real browser/WASM suite."""
import base64
import io
import wave

from playwright.sync_api import expect


def verify_editing_actions(page, snapshot, updated, drop_source, out, width):
    a = lambda name: page.locator(f'[data-arr="{name}"]')
    original = snapshot()
    # Keep the dropped test tracks short. All have identical audio but must be
    # reviewed and kept as independent tracks with separate IDs.
    wav_bytes = io.BytesIO()
    with wave.open(str(drop_source), 'rb') as source, wave.open(wav_bytes, 'wb') as target:
        target.setparams(source.getparams())
        target.writeframes(source.readframes(4800))
    page.evaluate('''encoded => {
        const drop = new DataTransfer();
        const pcm = Uint8Array.from(atob(encoded), byte => byte.charCodeAt(0));
        for (let i = 1; i <= 25; i++)
            drop.items.add(new File([pcm], `Drop part ${String(i).padStart(2, "0")}.wav`, { type: "audio/wav" }));
        document.querySelector('[data-arr="workspace"]').dispatchEvent(
            new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: drop }));
    }''', base64.b64encode(wav_bytes.getvalue()).decode('ascii'))
    expect(a('import-parts').locator('input')).to_have_count(25)
    expect(a('import-format-label')).to_be_hidden()
    expect(a('import-commit')).to_have_text('Add 25 tracks')
    assert snapshot()['revision'] == original['revision']
    a('import-commit').focus()
    a('import-commit').press('Enter')
    added = updated(original['revision'])
    lanes = added['arrangement']['lanes']
    assert len(lanes) == len(original['arrangement']['lanes']) + 25
    assert len({lane['id'] for lane in lanes}) == len(lanes)
    expect(a('edit-selected')).to_contain_text('Drop part 01')
    expect(a('browse-tracks')).to_be_focused()

    a('browse-tracks').tap()
    expect(a('track-picker')).to_be_visible()
    expect(a('track-choices').locator('button')).to_have_count(25)  # 24 tracks + load more
    expect(a('track-picker-close')).to_be_focused()
    a('track-search').fill('Drop part 25')
    a('track-choices').get_by_role('button', name='Drop part 25').tap()
    expect(a('picker-clip-heading')).to_contain_text('Drop part 25')
    expect(a('track-choices').locator('button')).to_have_count(1)
    page.screenshot(path=out / f'{width}-track-picker.png', animations='disabled')
    a('clip-choices').get_by_role('button', name='Drop part 25').tap()
    expect(a('track-picker')).to_be_hidden()
    expect(a('edit-selected')).to_contain_text('Drop part 25')
    expect(a('browse-tracks')).to_be_focused()
    last_lane = lanes[-1]
    assert a('lanes').locator(f'[data-lane-id="{last_lane["id"]}"]').evaluate('''row => {
        const scroller = row.closest("[data-arr=lanes]").getBoundingClientRect();
        const wave = row.getBoundingClientRect();
        return wave.top >= scroller.top + 35 && wave.bottom <= scroller.bottom + 1;
    }''')

    # Pick the second half of a split clip. A nonzero source offset exposes
    # accidental trim/replace behavior that a newly imported clip wouldn't.
    origin = next(lane for lane in lanes if lane['name'] == 'Shared drums')
    clip = next(part for part in origin['clips'] if part['source_start_frame'] > 0)
    a('browse-tracks').tap()
    a('track-search').fill(origin['name'])
    a('track-choices').get_by_role('button', name=origin['name']).tap()
    a('clip-choices').locator(f'[data-choice="{clip["id"]}"]').tap()
    seek_details = page.locator('#s-playback-details')
    if not seek_details.evaluate('el => el.open'):
        seek_details.locator('summary').click()
    page.locator('#s-seek').fill('0.75')
    a('move-clip').tap()
    a('move-cursor').tap()
    expect(a('move-start')).to_have_value('0.75')
    a('move-start').fill('1:76')
    a('move-apply').tap()
    expect(a('move-error')).to_contain_text('Enter seconds')
    assert snapshot()['revision'] == added['revision']
    page.keyboard.press('Escape')
    expect(a('move-sheet')).to_be_hidden()
    expect(a('move-clip')).to_be_focused()
    assert snapshot()['revision'] == added['revision']

    a('move-clip').tap()
    a('move-apply').tap()  # Same destination and start: don't create an Undo item.
    expect(a('move-sheet')).to_be_hidden()
    assert snapshot()['revision'] == added['revision']

    a('move-clip').tap()
    a('move-lane').select_option(last_lane['id'])
    a('move-zero').tap()
    a('move-forward').tap()
    expect(a('move-start')).to_have_value('0.1')
    a('move-start').fill('0:07,125')
    page.screenshot(path=out / f'{width}-move-sheet.png', animations='disabled')
    previous_edits = page.evaluate('()=>arrangementAudit.edits.length')
    a('move-apply').tap()
    moved = updated(added['revision'])
    expect(a('move-sheet')).to_be_hidden()
    moved_clip = next(part for part in moved['arrangement']['lanes'][-1]['clips'] if part['id'] == clip['id'])
    start = 342000
    assert moved_clip == {**clip, 'start_frame': start, 'end_frame': start + clip['end_frame'] - clip['start_frame']}
    assert moved['assets'] == added['assets'] and moved['revision'] == added['revision'] + 1
    assert page.evaluate('(offset)=>arrangementAudit.edits.slice(offset)', previous_edits) == [
        {'kind': 'move_clip', 'clip_id': clip['id'], 'lane_id': last_lane['id'], 'start_frame': start}]
    a('undo').tap()
    restored = updated(moved['revision'])
    assert restored['arrangement'] == added['arrangement']
    return restored
