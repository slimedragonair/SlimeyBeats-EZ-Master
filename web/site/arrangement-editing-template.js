export const arrangementEditStrip = `
 <div class="arr-edit-strip" data-arr="edit-strip" hidden>
  <div class="arr-edit-selection"><span class="arr-caption">EDITING</span><strong data-arr="edit-selected"></strong></div>
  <div class="arr-edit-actions"><button type="button" data-arr="browse-tracks" aria-haspopup="dialog">Browse tracks</button>
   <button type="button" class="primary" data-arr="move-clip" aria-haspopup="dialog">Move clip</button>
   <button type="button" data-arr="clip-actions" aria-haspopup="dialog">Clip actions</button></div>
 </div>`;

export const arrangementEditDialogs = `
 <dialog class="arr-sheet" data-arr="track-picker" aria-label="Browse tracks">
  <header class="arr-sheet-header"><div><h4>Browse tracks</h4><p class="small">Find a track, then choose a clip to edit.</p></div>
   <button type="button" data-arr="track-picker-close" autofocus>Done</button></header>
  <label class="arr-search"><span class="arr-caption">FIND A TRACK</span><input type="search" data-arr="track-search" placeholder="Track name or number"></label>
  <div class="arr-browse-list" data-arr="track-choices" role="group" aria-label="Tracks"></div>
  <section class="arr-picker-clips" data-arr="picker-clips" hidden>
   <h5 data-arr="picker-clip-heading"></h5>
   <div class="arr-browse-list" data-arr="clip-choices" role="group" aria-label="Clips on selected track"></div>
   <p class="small" data-arr="picker-clip-empty" hidden>No clips on this track.</p>
   <div class="arr-reorder-controls" role="group" aria-label="Change track order">
    <button type="button" data-arr="picker-up">Move track up</button><button type="button" data-arr="picker-down">Move track down</button>
   </div>
  </section>
 </dialog>
 <dialog class="arr-sheet" data-arr="move-sheet" aria-label="Move clip">
  <form data-arr="move-form" novalidate>
   <header class="arr-sheet-header"><div><h4>Move clip</h4><p class="small" data-arr="move-label"></p></div>
    <button type="button" data-arr="move-cancel" autofocus>Cancel</button></header>
   <p class="small">Change where it plays. Its length, trims and fades stay the same.</p>
   <div class="arr-fields">
    <label>Destination track<select data-arr="move-lane"></select></label>
    <label>Start in song <input data-arr="move-start" type="text" inputmode="decimal" placeholder="e.g. 12.5 or 1:23.5"></label>
   </div>
   <div class="arr-actions arr-move-shortcuts" role="group" aria-label="Set start time">
    <button type="button" data-arr="move-zero">Song start</button><button type="button" data-arr="move-cursor">Use playhead</button>
    <button type="button" data-arr="move-snap" title="Align either end of the clip to a point within 0.25 seconds">Snap to nearby edge</button>
    <button type="button" data-arr="move-back" aria-label="Earlier by 0.1 seconds">−0.1 s</button><button type="button" data-arr="move-forward" aria-label="Later by 0.1 seconds">+0.1 s</button>
   </div>
   <p data-arr="move-error" class="arr-error" role="alert" hidden></p>
   <button type="submit" data-arr="move-apply" class="primary">Apply move</button>
  </form>
 </dialog>`;
