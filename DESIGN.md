# DESIGN.md: Transcribber

Direction for every screen of the app. Product rules live in [APP.md](APP.md); this file only
decides how it looks and moves. Rewritten on 2026-12-05 for the redesign (run
`2026-12-05-ui-redesign`): the Liquid Glass look of 2026-12-04 is gone.

## Owner direction (verbatim)

2026-12-03 (still in force):

- „es soll so klein und schnell wie moglich sein und geil aussehen“
- anti-slop „ist genauso etwas, was wir nämlich nicht haben möchten beim Aussehen der Anwendung“

2026-12-05 (dictated; „Cloud“ is speech-to-text for „Claude“, „Whisper Flow“ for „Wispr Flow“):

- „So, wir möchten jetzt mal das UI upgraden, und zwar gefällt uns dieses Liquid Glass Design
  nicht. Das kann gerne nochmal ganz weg und ganz mit meinem Design hier oder mit dem
  Design-Style, den ich dir jetzt mitgebe, ausgetauscht werden.“
- „https://www.figma.com/@hijrat Sowas hierbei möchten wir auch diesen
  Farbwechsel haben, dass wenn man jetzt zum Beispiel Cloud nimmt, dass alles orange wird, wenn
  man. ChatGPT nimmt das alles so leicht grün wird auch wie bei ihm im Video und auch mit diesen
  ganzen Mikroanimationen.“
- „Ja, aber bei der Sprechblase, die quasi unten auftaucht, schau dir mal so Sachen an wie Super
  Whisper, Whisper Flow, Loom Voice, die Sachen, sowas. Und copy das einfach vom Aussehen. Diese
  Pille, die dort ist. Aber ansonsten, ja, bau das so.“

Decisions taken by the orchestrator on 2026-12-05 (the owner may overrule; spec D1 to D6): the
segments read „Claude Code“ and „Codex“; each shows a neutral terminal-prompt glyph (owner's decision
2026-12-13, replacing „each shows its provider's mark“); route colours come from
the riff (Claude Code copper, Codex sage green); the pill is neutral like Wispr Flow's and shows the
route colour only while finishing; dark only and Segoe UI Variable stay; no new features.

## Direction

A Windows 11 tray utility for a developer who dictates into terminals. Two surfaces:

- **Settings window: one opaque graphite card** in the design family of Hijrat's switcher riff.
  The window is the card: a lighter top edge, a graphite body, and a lower part that fills with a
  vertical gradient in the colour of the chosen route, with the route colour on the bottom rim and
  a glow at the bottom edge. Rows sit directly on the card under quiet section titles, as in the
  riff's list. The route is chosen with a segmented switcher at the bottom of the card, behind a
  hairline: unchosen segments are a muted mark and label, the chosen one is a white pill with dark
  text and the coloured mark. No translucency, no frosted panels, no specular light.
- **Dictation pill: Wispr Flow's look.** A small near-black capsule with a light cream rim and a row
  of white rounded bars that follow the voice. Live text appears beside the bars on the same dark
  surface (Superwhisper's way of showing live text), and the pill widens to make room for it. The
  route colour shows only while finishing, as a rim with a turning highlight (Wispr Flow's
  „Cleaning up“ state).

Rules kept from APP.md („Gestaltung“): system font Segoe UI Variable, no webfonts, no purple
gradients, no Inter, no emoji as symbols, no generic card grids, values only as CSS variables in
`ui/tokens.css`, dark only.

## Window material

- **Settings:** `tauri.conf.json` makes the window opaque (`"transparent": false`,
  `"backgroundColor": "#161518"`, so nothing white flashes before the page paints) and keeps the
  DWM shadow; `chrome::round_corners` asks DWM for its rounded corners. No accent-policy acrylic,
  no system backdrop: `chrome::apply_acrylic` and `ui/glass.js` are removed. A test
  (`settings_window_is_opaque_graphite` in `main.rs`) keeps the window opaque and dark.
- **Pill:** the overlay window is a fixed transparent stage of 560 x 176 logical px, sitting on the
  taskbar edge at the bottom centre of the active window's monitor. The page draws the pill at the
  stage's bottom centre with `--pill-shadow-room` (24 px) around it, so the pill floats 24 px above
  the taskbar and its soft shadow is never cut. The whole window takes no clicks
  (`WS_EX_TRANSPARENT | WS_EX_LAYERED`, set through Tauri's `set_ignore_cursor_events` and again in
  `overlay::apply_styles`), never activates (`WS_EX_NOACTIVATE`) and has no DWM corner or border
  (`chrome::hide_frame`). The window no longer changes size for an error and is no longer clipped
  by a region (`SetWindowRgn` is gone); the pill's shape is the page's. Tests in `overlay.rs` keep
  the style bits, the pill's height and fill, and the fit of the widest and tallest pill.
  **Not verified in the real app yet (spec AC-09, a later node):** click-through over the
  transparent area, and that a layered transparent WebView2 window still paints. If the window
  turned invisible, the known remedy is `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)`.

## Route colour

The root element carries `data-route` (`claude` or `codex`); `ui/tokens.css` maps it to six
registered colour properties (`@property`), so a change cross-fades every gradient built from them
over `--route-fade` (480 ms).

| Token | Claude Code | Codex | Reason |
| --- | --- | --- | --- |
| `--tint` | #6e453b | #3c655e | Riff samples of the lower card (colors.json, y1300) |
| `--tint-rim` | #7f4c3e | #446f68 | Riff samples of the bottom rim |
| `--tint-glow` | #8a5040 | #4b7d72 | Glow at the bottom edge: a lighter step of the rim, since the window cannot paint below itself as the riff's card does (riff glow #503029 / #30413e lies outside the card) |
| `--accent` | #d97757 | #3fae8c | Switch on, brand bars, row hover tint |
| `--focus` | #f2a383 | #86dcbd | Focus ring, light enough for 3:1 on the tinted lower card |
| `--mark`, `--claude-mark`, `--codex-mark` | #d97757 | #10a37f | The route glyph on the white pill and in the route row |

Measured hue of each route-coloured element in the rendered window (preview, 560 x 760 at 100 %,
`.harness/runs/2026-12-05-ui-redesign/evidence/n1/ac02-colours.json`):

| Element | Claude Code | Hue | Codex | Hue |
| --- | --- | --- | --- | --- |
| Lower gradient | #5a3b34 | 11.1° | #34534e | 170.3° |
| Glow at the bottom edge | #834d3f | 12.4° | #47776e | 168.8° |
| Switch on | #d97757 | 14.8° | #3fae8c | 161.6° |
| Focus ring | #f2a383 | 17.3° | #86dcbd | 158.4° |
| Chosen segment's mark | #d97757 | 14.8° | #10a37f | 165.3° |

## Tokens

All values are in `ui/tokens.css` with a comment; the ones that carry a decision:

- **Card:** `--card-top` #2c2a30 to `--card` #1c1b1f over the first 96 px, graphite to 42 % of the
  height, then the route tint mixed in at 24 % (60 % height), 56 % (77 %), 86 % (91 %) and fully at
  the bottom, after the riff's samples at y850 to y1300. `--card-edge-top` (white 14 %) is the
  lighter top edge, the bottom rim is 2 px of `--tint-rim` mixed with `--tint-glow`.
- **Text:** `--text` #f6f5f8, `--text-2` #d4d0d8 (hints, chip), `--text-3` #b6b2bb (section titles,
  plus signs; lightened from #aeaab3 on 2026-12-05, the darkest value of the same tint that keeps
  every text-3 use at 4.6:1 or more, after the clipboard switch moved "General" lower on the card), `--dock-text` #ebe8ee (unchosen segments and the status, on the fully tinted dock),
  `--error` #ffd5cc.
- **Controls:** outlined capsules (`--control-line` white 50 %, `--control` white 6 %), switch off
  `--track-off` #2f2e33 with a 1.5 px `--track-line` (white 53 %; 42 % before 2026-12-05, see
  "Contrast"), on in `--accent`, thumb
  `--thumb` #f4f3f6; keycaps `--key-face` #3b3a40 to #2b2a2f with a light top edge and a dark
  base; segment pill `--segment-pill` #fbfafc with `--on-pill` #18171a text.
- **Shape:** rows `--radius-row` 12 px, keycaps `--radius-key` 10 px, everything else a capsule
  (`--radius-pill`); segments 44 px tall with a 4 px inset.
- **Pill:** `--pill-height` 40 px, `--pill-fill` #111113, `--pill-rim` cream rgba(244, 238, 226,
  0.92) at `--pill-rim-width` 1.5 px, 13 bars of `--pill-bar-width` 3 px with `--pill-bar-gap`
  3 px between `--pill-bar-min` 4 px and `--pill-bar-max` 20 px, `--pill-max-width` 480 px,
  `--pill-error-max-height` 128 px, finishing rim `--claude-rim-bright` #f0916b /
  `--codex-rim-bright` #5fd0aa over `--claude-rim` / `--codex-rim`.

## Motion

MOTION 3: motion explains a change (a route chosen, a section arriving, a key pressed, the voice);
nothing loops at rest. Under `prefers-reduced-motion: reduce` (Windows „Animationseffekte“ off)
every transition and animation is off: a route change, a switch and the opening are instant, the
pill's bars step at most four times a second.

| What | How | Time |
| --- | --- | --- |
| Route colours | Registered colour tokens cross-fade | `--route-fade` 480 ms |
| Segment pill | Leading edge moves first, trailing edge `--pill-lag` later: the pill stretches across both segments and contracts | `--pill-move` 280 ms + `--pill-lag` 120 ms |
| Segment label and mark | Light to dark (and back) while the pill passes under them | 280 ms after 120 ms |
| Route text (mark, name, sign-in, mode chip, language hint) | Blurs out and fades, then sharpens in row by row | out `--swap-out` 140 ms, in `--swap-in` 260 ms, `--swap-step` 60 ms apart |
| Opening | The five sections rise in with a blur, one after another | `--enter` 220 ms, `--enter-step` 40 ms apart, all in by 380 ms |
| Switch | The thumb travels with a spring and overshoots (`--ease-spring`) | `--spring` 420 ms |
| Row hover | A faint tint in the route colour (`--row-hover`) fades in | `--hover` 160 ms |
| Hotkey capture | The keycaps press away one after another, the dashed slot sharpens in, held keys pop in with a spring | 140 ms + up to 90 ms stagger, 260 ms, 420 ms |
| Risk notice | The panel rises in with a short blur; it closes at once | `--enter` 220 ms |
| Pill appears | Rises in | 200 ms |
| Pill widens for live text | Width transition, centred; the text is revealed word by word in step with the width (a mask ends after the last whole word that fits), so no word shows cut by the growing edge | `--pill-widen` 300 ms |
| Pill bars | Follow the level each frame (rise fast, hold while level events come, fall back), each bar its own weight (0.92 to 1) and a drift of up to 4 %; at full level every bar is above 80 % of its range | per frame, only while listening and visible |
| Finishing | Route-coloured rim with a turning highlight, bars breathe | `--pill-rim-turn` 1600 ms, 6 turns, then the coloured rim stays |

Frame sequences of each are in `.harness/runs/2026-12-05-ui-redesign/evidence/n1/sequences/` (and
`reduced/`); their measured values in `sequences.json`. With the window open and idle for 2 s no
animation frame is requested and no animation runs (`ac06-idle.json`).

## Contrast

Measured on rendered pixels (preview, `pixels.py`): each text line's colour against every pixel of
the same render with all text made transparent inside the line's box, the worst pixel counts;
both routes, top and scrolled to the bottom, English and German, 560 x 760 at 125 % and 500 x 600 at
150 %. Floor 4.5:1 for text (all text here is under 18.66 px bold or 24 px, so the body floor
applies throughout), 3:1 for control boundaries. Raw data:
`.harness/runs/2026-12-05-clipboard-copy/evidence/preview/ac12-contrast.json` (measured
2026-12-05 with the clipboard switch in place; the redesign's first measurement is in
`.harness/runs/2026-12-05-ui-redesign/evidence/n1/ac12-contrast.json`).

| Route | Text | Colour | Worst background pixel | Ratio |
| --- | --- | --- | --- | --- |
| Claude Code | Change button label | #f6f5f8 | #2a292d | 13.30 |
| Claude Code | Keycap label (19 px) | #f6f5f8 | #38373c | 10.86 |
| Claude Code | Mode chip | #d4d0d8 | #1c1b1f | 11.27 |
| Claude Code | Plus between keycaps | #b6b2bb | #1e1d21 | 8.04 |
| Claude Code | Route name | #f6f5f8 | #1c1b1f | 15.77 |
| Claude Code | Row hint (12 px) | #d4d0d8 | #48322e | 7.80 |
| Claude Code | Row label / unchosen segment label | #ebe8ee | #73483c | 6.36 |
| Claude Code | Save status / error in the dock (12 px) | #ffd5cc | #623f37 | 6.84 |
| Claude Code | Section title (12 px, semibold) | #b6b2bb | #4f3531 | 5.34 |
| Claude Code | Select value | #f6f5f8 | #634640 | 7.79 |
| Claude Code | Sign-in line | #d4d0d8 | #1c1b1f | 11.27 |
| Codex | Change button label | #f6f5f8 | #2a292d | 13.30 |
| Codex | Keycap label (19 px) | #f6f5f8 | #38373c | 10.86 |
| Codex | Mode chip | #d4d0d8 | #1c1b1f | 11.27 |
| Codex | Plus between keycaps | #b6b2bb | #1e1d21 | 8.04 |
| Codex | Route name | #f6f5f8 | #1c1b1f | 15.77 |
| Codex | Row hint (12 px) | #d4d0d8 | #2e4341 | 6.92 |
| Codex | Row label / unchosen segment label | #ebe8ee | #416b64 | 4.93 |
| Codex | Save status / error in the dock (12 px) | #ffd5cc | #375a55 | 5.68 |
| Codex | Section title (12 px, semibold) | #b6b2bb | #304946 | 4.65 |
| Codex | Select value | #f6f5f8 | #405c58 | 6.69 |
| Codex | Sign-in line | #d4d0d8 | #1c1b1f | 11.27 |

Control boundaries (the line or fill of a control against the card right outside it; for a 1 px
line, the brightest pixel of the two device pixel rows it covers):

| Route | Boundary | Control | Card outside | Ratio |
| --- | --- | --- | --- | --- |
| Claude Code | button: outline | #7b7a7c | #1e1d22 | 3.92 |
| Claude Code | chosen segment: white pill | #fbfafc | #613e35 | 8.97 |
| Claude Code | mode chip: outline | #8e8d8f | #1c1b1f | 5.19 |
| Claude Code | select: outline | #706f72 | #1c1b1f | 3.43 |
| Claude Code | switch off: track line | #858588 | #362828 | 3.83 |
| Claude Code | switch on: track | #d97757 | #553833 | 3.36 |
| Codex | button: outline | #7b7a7c | #1e1d22 | 3.92 |
| Codex | chosen segment: white pill | #fbfafc | #365954 | 7.44 |
| Codex | mode chip: outline | #8e8d8f | #1c1b1f | 5.19 |
| Codex | select: outline | #706f72 | #1c1b1f | 3.43 |
| Codex | switch off: track line | #858588 | #263333 | 3.56 |
| Codex | switch on: track | #3fae8c | #324e4b | 3.29 |

Computed from tokens (no varying background):

| Pair | Ratio |
| --- | --- |
| Focus ring Claude Code #f2a383 on the card #1c1b1f / on the dock #654038 | 8.44 / 4.41 |
| Focus ring Codex #86dcbd on the card #1c1b1f / on the dock #3c645d | 10.59 / 4.09 |
| Chosen segment label #18171a on the pill #fbfafc | 17.16 |
| Pill text #f7f7f8 on #111113 | 17.62 |
| Pill words still being recognised #a9a9b1 on #111113 | 8.08 |
| Pill error #ffb4a8 on #111113 | 11.09 |
| Pill done mark #b8ecd2 on #111113 | 14.34 |
| Pill fill #111113 against a white desktop | 18.86 |
| Pill rim (cream) against a dark desktop #1d1d20 | 14.42 |

## Risk notice

Owner's decision 2026-12-13 (spec 2026-12-13c, D5): until the user has accepted the risk notice
once, it lies over the settings card as a modal panel, and no dictation starts. The panel uses the
card's lighter top colour `--card-top` with the top edge `--card-edge-top`, a `--hairline`
border, the white pill's shadow `--segment-pill-shadow` and `--radius-row` corners; it is at most
440 px wide and centred below the title bar, and it scrolls inside itself if the window is too low.
Behind it the card is dimmed with `--card` at 78 % and inert, so no setting is reachable by mouse,
Tab or screen reader; Tab stays on the panel's two buttons, and Escape or a click beside the panel
does nothing. The title bar stays usable, so the window can still be moved, minimised and closed;
the notice comes back the next time the window opens. The title is `--font-display` 18 px
semibold in `--text`, the three paragraphs are `--text-2`; then the primary button „I understand,
continue“ in the white of the chosen segment (`--segment-pill` with `--on-pill` text) and the
outlined capsule „Quit Transcribber“. A failed save shows its message in `--error` above the
buttons. Contrast from the tokens: title 13.06:1, paragraphs 9.33:1, error 10.56:1 on
`--card-top`; the primary label 17.16:1 on `--segment-pill`.

## Tray icon

The tray icon shows the dictation state. A co-developer chose on 2026-12-07: three states, ready grey and
recording red. The building agent chose the rest *(Vorschlag)*: the finishing look (the app icon
unchanged), the grey #8a8990, and showing the opening microphone as recording. All three are painted from the app icon (`src-tauri/icons/icon.ico`: tile #161618, bars
#ff6a3d) in `src-tauri/src/tray.rs`, which keeps each pixel's share of the bar colour, so the
shape and its smooth edges stay the same.

| State | When | Tile | Bars | Tooltip |
| --- | --- | --- | --- | --- |
| Ready | No dictation | #161618 (unchanged) | #8a8990, dimmed | „Transcribber: bereit“ |
| Recording | From the key press until the microphone closes after the second press (it is open or opening) | #c42b1c (`--close`) | #f7f7f8 (`--pill-bar`) | „Transcribber: nimmt auf“ |
| Finishing | Microphone off, the last text is still being typed | #161618 | #ff6a3d (the app icon unchanged) | „Transcribber: wird abgeschlossen“ |

Contrast (WCAG ratio): ready bars #8a8990 on the tile 5.22; recording bars on the red tile 5.29;
finishing bars on the tile 6.35; the red tile against a dark taskbar #1c1c1c 3.01. The dark tile
is nearly as dark as a dark taskbar (1.06), so there the ready icon reads as grey bars alone.

A co-developer asked on 2026-12-08 for a switch for the tray icon and one for the pill, so that both, one or
neither can be shown. The building agent chose the rest *(Vorschlag)*: both switches sit in
"General" above "Start with Windows" and are on by default; the tray icon switch hides the icon
completely (Windows' `NIS_HIDDEN`, the icon stays registered and keeps following the state); with
the pill off, an error or a notice still brings the pill up, because errors must stay visible.

## References

All in `.harness/runs/2026-12-05-ui-redesign/reference/` (captured 2026-12-05):

- Hijrat's Figma riff „Figma · Claude · ChatGPT“ switcher (`switcher-*.png`, `switcher-video.ts`,
  sampled colours `colors.json`): the card, the segmented switcher, the colour change and the
  micro-animations.
- Hijrat's „Voice note“ riff (`voice-note-*`): motion ideas only.
- Wispr Flow's pill (`wispr-flow-pills.png`, from wisprflow.ai): the pill's look.
- Superwhisper's recording window (`superwhisper-window-*.png`, from
  superwhisper.com/docs/get-started/interface-rec-window): live text on the dark surface.
- Route glyph: drawn for this project on 2026-12-13; the provider marks it replaced were removed
  (owner's decision 2026-12-13). Details in [docs/provenance.md](docs/provenance.md).
