export const arrangementClipActionsTemplate = `
 <dialog class="arr-sheet" data-arr="clip-actions-sheet" aria-label="Clip actions">
  <form data-arr="clip-actions-form" novalidate>
   <header class="arr-sheet-header">
    <div><h4 data-arr="clip-actions-title" tabindex="-1">Clip actions</h4>
     <p class="small" data-arr="clip-actions-label"></p></div>
    <button type="button" data-arr="clip-actions-close" autofocus>Close</button>
   </header>
   <div class="arr-clip-choices" data-arr="clip-actions-list">
    <button type="button" data-arr="clip-menu-split"><strong>Split</strong><small>Cut into two clips</small></button>
    <button type="button" data-arr="clip-menu-trim"><strong>Trim</strong><small>Keep only part of this clip</small></button>
    <button type="button" data-arr="clip-menu-rename"><strong>Rename</strong><small>Change the clip label</small></button>
    <button type="button" data-arr="clip-menu-delete"><strong>Delete</strong><small>Remove from the timeline</small></button>
   </div>
   <section data-arr="clip-action-split" hidden>
    <p class="small">Both halves stay in place. Use the playhead or enter a time inside the clip.</p>
    <div class="arr-fields arr-single-field"><label>Split at song time (seconds)
     <input data-arr="clip-action-split-time" type="text" inputmode="decimal" placeholder="e.g. 12.5"></label></div>
    <div class="arr-actions arr-clip-time-actions">
     <button type="button" data-arr="clip-action-split-playhead">Use playhead</button>
     <button type="button" data-arr="clip-action-split-middle">Use midpoint</button>
    </div>
   </section>
   <section data-arr="clip-action-trim" hidden>
    <p class="small">Keep the audio between these song times. Other clips stay in place.</p>
    <div class="arr-fields">
     <label>Keep from (seconds)<input data-arr="clip-action-trim-start" type="text" inputmode="decimal"></label>
     <label>Keep until (seconds)<input data-arr="clip-action-trim-end" type="text" inputmode="decimal"></label>
    </div>
    <div class="arr-actions arr-clip-time-actions">
     <button type="button" data-arr="clip-action-trim-start-playhead">Start at playhead</button>
     <button type="button" data-arr="clip-action-trim-end-playhead">End at playhead</button>
    </div>
   </section>
   <section data-arr="clip-action-rename" hidden>
    <div class="arr-fields arr-single-field"><label>Clip name
     <input data-arr="clip-action-name" type="text" maxlength="512"></label></div>
    <p class="small">Leave blank to use the source name.</p>
   </section>
   <section data-arr="clip-action-delete" hidden>
    <p>Remove this clip from the arrangement?</p>
    <p class="small">The source audio and other clips stay intact. Undo brings this clip back.</p>
   </section>
   <p data-arr="clip-actions-error" class="arr-error" role="alert" hidden></p>
   <div class="arr-actions arr-clip-footer" data-arr="clip-actions-footer" hidden>
    <button type="button" data-arr="clip-actions-back">Back</button>
    <button type="submit" data-arr="clip-actions-apply" class="primary"></button>
   </div>
  </form>
 </dialog>`;
