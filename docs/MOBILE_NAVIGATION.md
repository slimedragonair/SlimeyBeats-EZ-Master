# Phone navigation

At 680 CSS pixels or narrower, select a page to jump past the import and
mastering settings. **Manual EQ** puts the selected band's gain next to the
graph. Tap the current page again to return to its start. Keyboard activation
of Manual EQ focuses the slider; use the arrow keys to edit.
Choose **Show queue** above the editor to open or skip the next waiting mix.
Export first if you want to keep the current master.

`web/site/mobile-navigation.js` saves offsets relative to each pane before the
tab handler runs and restores them after the page changes. It moves the existing
band controls, so values and audio handlers stay attached. The matching CSS
keeps Pages within reach. Playback and meter updates never trigger navigation.

Run `python -B web/tools/verify_mobile_navigation.py --site web/dist` against a
matching static build. The test uses local synthetic WAVs and headless Chromium
at 320×720, 390×844 and 430×932. Check touch playback, safe areas and browser
toolbar changes on a physical phone separately.
