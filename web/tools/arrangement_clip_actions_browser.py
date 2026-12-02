"""Exercise the clip menu in the real browser editor, including Undo."""
from playwright.sync_api import expect


def verify_clip_menu(page, snapshot, updated, out, width):
    a = lambda name: page.locator(f'[data-arr="{name}"]')
    page.set_viewport_size({'width': width, 'height': 620})
    original = snapshot()
    lane = next(lane for lane in original['arrangement']['lanes'] if lane['name'] == 'Shared drums')
    clip_id = a('clip-select').input_value()
    clip = next(clip for clip in lane['clips'] if clip['id'] == clip_id)
    rate = original['arrangement']['sample_rate']
    assert clip['source_start_frame'] > 0

    def menu():
        a('clip-actions').tap()
        expect(a('clip-actions-list')).to_be_visible()
        expect(a('clip-actions-close')).to_be_focused()

    def choose(action):
        menu()
        a(f'clip-menu-{action}').tap()
        expect(a(f'clip-action-{action}')).to_be_visible()

    def apply(previous, kind):
        edit_count = page.evaluate('()=>arrangementAudit.edits.length')
        a('clip-actions-apply').tap()
        current = updated(previous['revision'])
        expect(a('clip-actions-sheet')).to_be_hidden()
        assert current['assets'] == original['assets'] and current['revision'] == previous['revision'] + 1
        edits = page.evaluate('(count)=>arrangementAudit.edits.slice(count)', edit_count)
        assert len(edits) == 1 and edits[0]['kind'] == kind
        return current, edits[0]

    def find(state, id):
        return next((clip for track in state['arrangement']['lanes'] for clip in track['clips'] if clip['id'] == id), None)

    def undo(previous, restored):
        a('undo').tap()
        current = updated(previous['revision'])
        assert current['arrangement'] == restored['arrangement']
        return current

    menu()
    sheet = a('clip-actions-sheet').bounding_box()
    assert 0 <= sheet['x'] and sheet['x'] + sheet['width'] <= width and sheet['y'] >= 0, sheet
    for action in ['split', 'trim', 'rename', 'delete']:
        button = a(f'clip-menu-{action}').bounding_box()
        assert min(button['width'], button['height']) >= 44, button
    page.screenshot(path=out / f'{width}-clip-menu.png', animations='disabled')
    a('clip-menu-delete').tap()
    expect(a('clip-action-delete')).to_contain_text('Undo brings this clip back')
    a('clip-actions-back').tap()
    expect(a('clip-menu-delete')).to_be_focused()
    page.keyboard.press('Escape')
    expect(a('clip-actions-sheet')).to_be_hidden()
    expect(a('clip-actions')).to_be_focused()
    assert snapshot()['revision'] == original['revision']

    choose('rename')
    name = 'Solo tail'
    a('clip-action-name').fill(name)
    renamed, rename = apply(original, 'set_clip_name')
    assert rename == {'kind': 'set_clip_name', 'clip_id': clip_id, 'name': name}
    assert find(renamed, clip_id) == {**clip, 'name': name}
    expect(a('edit-selected')).to_contain_text(name)

    choose('trim')
    first, last = clip['start_frame'] + rate // 4, clip['end_frame'] - rate // 2
    a('clip-action-trim-start').fill(str(first / rate))
    a('clip-action-trim-end').fill(str((clip['end_frame'] + 1) / rate))
    a('clip-actions-apply').tap()
    expect(a('clip-actions-error')).to_contain_text('within the selected clip')
    assert snapshot()['revision'] == renamed['revision']
    a('clip-action-trim-end').fill(str(last / rate).replace('.', ','))
    expect(a('clip-actions-error')).to_be_hidden()
    page.screenshot(path=out / f'{width}-clip-trim.png', animations='disabled')
    trimmed, trim = apply(renamed, 'trim_clip')
    source = clip['source_start_frame'] + rate // 4
    assert trim == {'kind': 'trim_clip', 'clip_id': clip_id, 'start_frame': first, 'end_frame': last, 'source_start_frame': source}
    part = find(trimmed, clip_id)
    assert part['start_frame'] == first and part['end_frame'] == last and part['source_start_frame'] == source
    for other in lane['clips']:
        if other['id'] != clip_id:
            assert find(trimmed, other['id']) == other

    playhead = first + rate // 10
    page.locator('#s-seek').fill(str(playhead / rate))
    choose('split')
    a('clip-action-split-playhead').tap()
    assert round(float(a('clip-action-split-time').input_value()) * rate) == playhead
    a('clip-action-split-time').fill(str(last / rate))
    a('clip-actions-apply').tap()
    expect(a('clip-actions-error')).to_contain_text('inside the clip')
    assert snapshot()['revision'] == trimmed['revision']
    a('clip-action-split-middle').tap()
    cut = first + (last - first) // 2
    assert round(float(a('clip-action-split-time').input_value()) * rate) == cut
    split, split_edit = apply(trimmed, 'split_clip')
    right_id = split_edit['new_clip_id']
    left, right = find(split, clip_id), find(split, right_id)
    assert split_edit['at_frame'] == left['end_frame'] == right['start_frame'] == cut
    assert right['source_start_frame'] == source + cut - first and right['end_frame'] == last
    expect(a('clip-select')).to_have_value(right_id)

    choose('delete')
    deleted, delete = apply(split, 'delete_clip')
    assert delete == {'kind': 'delete_clip', 'clip_id': right_id}
    assert find(deleted, right_id) is None and find(deleted, clip_id) == left
    assert len(deleted['arrangement']['lanes']) == len(original['arrangement']['lanes'])
    restored = undo(deleted, split)
    restored = undo(restored, trimmed)
    restored = undo(restored, renamed)
    restored = undo(restored, original)

    if width == 320:
        a('browse-tracks').tap()
        a('track-search').fill('Drop part 25')
        a('track-choices').get_by_role('button', name='Drop part 25').tap()
        a('clip-choices').get_by_role('button', name='Drop part 25').tap()
        choose('delete')
        removed, edit = apply(restored, 'delete_clip')
        empty_lane = next(lane for lane in removed['arrangement']['lanes'] if lane['name'] == 'Drop part 25')
        assert not empty_lane['clips'] and find(removed, edit['clip_id']) is None
        expect(a('clip-actions')).to_be_disabled()
        expect(a('browse-tracks')).to_be_focused()
        restored = undo(removed, original)
    else:
        page.set_viewport_size({'width': 1100, 'height': 800})
        a('clip-actions').focus()
        a('clip-actions').press('Enter')
        expect(a('clip-actions-close')).to_be_focused()
        page.keyboard.press('Escape')
        expect(a('clip-actions')).to_be_focused()
    return restored
