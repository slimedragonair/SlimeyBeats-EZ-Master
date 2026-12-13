# Reading a master outcome

Overview and Report show one listening suggestion. Open **Preview levels & delivery**
for the evidence. Loudness range (LU) and crest factor (dB) are different readings;
neither the target nor the warning is a quality score.

- **Requested** is the custom or resolved profile target. A loudness reference
  can replace it before gain protection caps the **effective target**. A cap
  limits the target; it does not promise that amount of gain was applied.
- **Before manual EQ** comes from the automatic limiter/guard, not the final file.
  A silent or very short input skips makeup. Default zero limiter values are
  not measurements in this case.
- **Measured preview** is the desktop's last resolved revision or the browser's
  original pre-EQ preview. Desktop refreshes after EQ settles. Browser meters
  stay on the original preview; export measures the file with the current EQ.
- **Decoded** readings belong to each reported file. An encoding retry can trim
  one format independently. Planned desktop rates can change after export.
  Browser input is already decoded; the original rate is shown only when a
  bounded WAV, FLAC or gapless MP3 header identifies it.

The engine stores `target_decision` under the limiter or peak guard stage's
`detail`, so replacing `configuration` during desktop preview cannot erase it.
`Report.target_lufs` stays effective. Native `gui/master_outcome.rs` and browser
`master-outcome.js` read structured fields only. Older or sanitized reports may
lack the decision or decoded results. Missing values remain unavailable. The
browser panel reads `player.analysis` because export can replace `report.output`.
Raw stages are under **Advanced** in Report.
