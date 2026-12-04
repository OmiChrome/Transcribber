# DESIGN.md: Transcribber

Direction for every screen of the app. Product rules live in [APP.md](APP.md); this file only
decides how it looks and moves. Checked against antislop (miqdadbadjuber/anti-slop) on 2026-12-03;
direction strengthened on 2026-12-04; Live glass (prototype A) adopted on 2026-12-04 (see "Owner
direction" and "Material: Live glass").

## Owner direction (verbatim)

2026-12-03:

- „es soll so klein und schnell wie moglich sein und geil aussehen“
- „in dem geil aussehenden modernen Menü. Dann soll so ein bisschen liquidless sein“
- „Also einerseits möchten wir hier wirklich Liquid Glass haben.“
- anti-slop „ist genauso etwas, was wir nämlich nicht haben möchten beim Aussehen der Anwendung“

2026-12-04 („Liquid Less“ is speech-to-text for „Liquid Glass“):

- „Da ist mir zu wenig Liquid Less da. Es muss geiler sein.“
- „Es muss weniger Fehler haben, weniger Edge-Case-Bugs in der Oberfläche“
- After the B3 look: „Das ist bislang noch kein wirkliches Liquid Glass.“
- After opening prototypes A and B in Edge: „A ist besser.“
- After seeing the real-app screenshots (real5): „Nur eine Sache noch, wenn du dir mal die
  Screenshots anguckst, oben und unten diese Leiste müssen noch weg. Dass die auch so dunkler ist
  oder so. Das muss nativ ineinander übergehen.“ This supersedes AC-05(a) of the run's frozen spec
  (the title bar as its own glass layer that blurs content scrolled under it) by the owner's
  explicit instruction; see "One sheet" under Material.

## Design Read

Reading this as: a Windows 11 tray utility (one settings sheet, one floating dictation capsule) for
a developer who dictates into terminals, in a Liquid Glass material language, dial
ENERGY 3 / RHYTHM 1 / MOTION 2.

- ENERGY 3 (was 2): the owner asked for clearly more glass („Es muss geiler sein“). Still a tool that
  sits next to work: no rainbow gradients, no glow on everything, no blur that costs readability.
- RHYTHM 1: a settings sheet is read top to bottom; predictable grouping beats variety.
- MOTION 2: transitions that explain state (bar appears, meter follows the voice, a pressed control
  gives and springs back), no idle loops.

## Material: Live glass (adopted 2026-12-04)

**Owner decision.** After the B3 look the owner said on 2026-12-04: „Das ist bislang noch kein
wirkliches Liquid Glass.“ Two interactive prototypes were built (run 2026-12-04-ui-polish,
`proto/`): A "Live glass" and B "Lens glass". After opening both in Edge: „A ist besser.“ A is
the look of the app; B is dropped. The dark theme of the earlier nodes (an 80 % tint over the
whole sheet) is gone and must not come back.

What A is: the settings window keeps showing the desktop and every window behind it, blurred by
DWM, also while it is inactive; the dictation bar is a clean glass capsule of its own, with no OS
blur (see "Bar without OS blur"). The page can only paint over the blur, never bend it, so the
glass comes from light:

- **Window glass (DWM): accent-policy acrylic, set from Rust.** Measured on 2026-12-04 on the
  owner's PC (Windows 11 build 26300), with test pictures in the run's probe folder:
  - Tauri's `windowEffects` "blur" (accent `ACCENT_ENABLE_BLURBEHIND`) renders **solid black**
    there. That is why the real app looked black and the bar was always dark.
  - The DWM system backdrop acrylic (Tauri "acrylic", `DWMWA_SYSTEMBACKDROP_TYPE`) works only
    while the window is active and turns solid grey when it is inactive.
  - `SetWindowCompositionAttribute(WCA_ACCENT_POLICY)` with `ACCENT_ENABLE_ACRYLICBLURBEHIND` (4),
    flags 2 and the tint `0x30101010` (ABGR) shows the blurred desktop **both active and
    inactive**. With the tint `0x01000000` it renders black: the tint alpha must not be near zero.

  So the settings window's live backdrop comes from that accent-policy acrylic:
  `chrome::apply_acrylic` in `src-tauri/src/chrome.rs`, called when the settings window is built.
  `tauri.conf.json` sets no `windowEffects` (it would lay the black blur over ours); the page's
  tints sit on top of the window tint.
- **Grey settings tint.** `SETTINGS_TINT` is 0x0C over a neutral grey rgb 0x70 (ABGR
  `0x0C707070`). Measured on 2026-12-04 on the real release build (tints changed on the running
  window from another process): the lightness follows the tint colour, not its alpha. A dark tint
  (rgb 16, 18, 24) renders near black over a light wallpaper at every alpha from 0x06 to 0x30, which
  made the window much darker than prototype A; the grey tint at 0x0C shows the blurred desktop as
  light as A. Alpha 0x06 still renders correctly, 0x01 renders solid black, so a compile-time check
  keeps the tint alpha at or above 0x06. The acrylic takes its lightness from the tint colour over
  any desktop: over a white page the open sheet reads about rgb 102 on screen.
- **Region finding.** The accent-policy acrylic ignores `SetWindowRgn` (build 26300, seen on the
  Tauri bar with its capsule region and on a plain WinForms probe): the blur fills the whole window
  rectangle with DWM's 8 px corners, so a dark rectangle showed around the capsule. A blurred shape
  other than DWM's rounded rectangle is not possible this way.
- **Bar without OS blur.** Shown both shapes on 2026-12-04 (evidence/bar-shape-choice.png, row 1 the
  capsule), the owner chose: „1 Kapsel“, the capsule without OS blur. So the bar gets no acrylic.
  `overlay::prepare` calls `chrome::hide_frame` instead: `DWMWA_WINDOW_CORNER_PREFERENCE` =
  `DWMWCP_DONOTROUND` and `DWMWA_BORDER_COLOR` = `DWMWA_COLOR_NONE` (0xFFFFFFFE), so DWM draws
  no corner and no border, and the capsule region (`overlay.rs`, `clip_to_capsule`) clips the
  window cleanly. `tauri.conf.json` sets `"shadow": false` on the bar (the DWM shadow drew white
  fringes outside the capsule); the settings window keeps `transparent` and `shadow`. Without the
  blur the desktop shows sharp behind the bar, so the capsule fill is denser (`--capsule`, see
  "Local tint where text sits") and text behind the bar does not read through it.
  **Not verified:** drag smoothness of the settings window (window-vibrancy documents lag "when
  resizing or dragging" for the blur effects on build 22621; dragging on build 26300 has not been
  tried), and what the settings window shows with Windows "Transparency effects" off.
- **One sheet (2026-12-04, b8).** The owner's words: „oben und unten diese Leiste müssen noch weg
  ... Das muss nativ ineinander übergehen.“ The title bar and the footer have no surface of their
  own any more: no tint, no rim or hairline, no shadow (also none while content is scrolled), no
  backdrop filter. They keep their content, layout, drag region and window buttons (the buttons
  still light up on hover). The content no longer passes under them: the scroll area lies between
  them and fades its content out at its top and bottom edge (a mask, `--edge-fade` 28 px, eased so it reaches zero just before the edge; a linear 20 px fade left the next panel's bright rim visible as an arc above the footer). A fade
  shows only where more content lies beyond that edge and grows with the distance scrolled
  (`settings.js` sets `--fade-top` and `--fade-bottom`), so at the top of the scroll the first
  panel and at the bottom the last panel are not dimmed. The scrollbar's column is kept out of the
  mask, so the thumb stays fully visible inside the scroll area.
- **CSS backdrop-filter does not blur in the app (finding, 2026-12-04).** In the transparent
  WebView2 window it only dims; it blurs only when the `html` element has an opaque background
  (CDP probe by the controller with a test div: transparent, 2 % background and `isolation` all
  unblurred; opaque `html` blurred). So the bars never blurred in the product, and neither did the
  switch bead's lens or the bars' edge refraction. All `backdrop-filter` is gone from `ui/`, and
  with it the SVG displacement code in `glass.js` that only fed it. The Edge preview renders on an
  opaque page and would show the blur; its checks now fail on any `backdrop-filter`.
- **Light sheet.** The whole sheet gets only a light tint (`--sheet`: 14 % at the top to 20 % at
  the bottom, plus a 12 % white sheen from the upper left), so the wallpaper or the window behind
  stays visibly present between the panels and along the edges. The brand and the save status now
  sit directly on the sheet (quitting is only in the tray menu since 2026-12-04, owner: „Ja, ich denke, das passiert zu leicht aus Versehen. Ja, lieber ins Tray-Menü muss das rein und dann startet das Ding auch mal wieder komplett, dass es funktioniert.“), which reads about rgb 103 on screen over a
  white page (near 4.7:1 for light text). Under the 12 % sheen the brand fell to 3.8:1 in the
  preview, so the sheet gets a soft extra tint toward the top and the bottom edge: 24 % at the top
  edge fading to nothing over 96 px, 22 % at the bottom edge fading over 96 px. It spans about twice
  the bar height and has no edge, so it does not read as a band.
- **Local tint where text sits.** Each section is one panel of smoky glass (`--panel`, 39 % to
  42 %) with its title inside (the titles used to sit on the open sheet, where no text can stay
  legible over a white window). The sheet, panel and card tints are 0.7 of their earlier values,
  which brought the window to prototype A's lightness; at 0.35 "Quit Transcribber" in the footer
  fell below 4.5:1 on the real screen, so they stay at 0.7. The dictation bar has no blur behind
  it, so its capsule is dense (`--capsule`: 90 % at the top edge, 95 % behind the line, 92 % at
  the bottom edge; the 120 px error slab the same). At 70 / 90 / 76 % the lines of a white page still read
  through the real bar (evidence/real5-white-en-bar-listening.png), at 82 / 92 / 92 / 86 % faintly
  (real6-white-en-bar-listening.png); at 90 / 95 / 95 / 92 % only a trace remains (real7). A test in
  `overlay.rs` (`capsule_hides_the_page_behind_it`) keeps every stop at or above these values.
- **Shadow under text.** Every text carries a soft dark shadow that follows the letters (`--halo`).
- **Rims and thickness.** Every glass object (panels, route cards, buttons, selects, keycaps, the
  bar's lens and chip) has a 1 px rim ring (`mask-composite: exclude`): bright on top, faint at the
  sides, brighter again at the bottom; inner light along the top and bottom edges; a faint chromatic
  fringe (blue on the left edge, warm on the right) (`--thick`); a bright band along the top that
  stays above the text line.
- **Clear glass controls.** Buttons, selects and keycaps are clear: a bright top band and a slight
  darkening across the text line (`--control`, `--key`), no grey fill.
- **Pointer highlight.** While the pointer moves, every glass object gets the pointer position in
  its own coordinates once per frame (`glass.js`: `--lx`, `--ly`, `--lo`); its rim and surface
  light up around the pointer, and so does the window's own rim. Nothing is computed at rest.
- **Liquid press.** A pressed button, select, route card or switch swells a little (scale 1.025 to
  1.045), its rim brightens and a glow spreads from the press point; on release it springs back past
  its rest size (`--ease-liquid`, 560 ms).
- **Route lens.** One glass lens rests on the chosen route card (accent rim, faint accent light).
  When another card is chosen it turns clear, slides there in 620 ms, stretching a little on the
  way (1.1 x 0.95 at mid-slide), and settles. Unlike the prototype it does not refract: in both
  prototypes the in-page displacement tore the picture mid-slide (the empty radio was pulled into a
  drop, the gap between the cards into a seam) and the text under it jumped by 10 % when the lens
  started and stopped. A clear lens slides cleanly.
- **Switches.** The tracks are glass like the other controls (`--track`, `--track-on`): a
  translucent fill (off: 20 to 32 % black; on: the accent at 84 to 90 %, so it reads orange at a
  glance), a light band along the top (`--track-band`, 12 % white), a bright top rim and a darker
  lower edge. Before b8 the on track was a flat opaque orange and the off track an inset well with
  a lighter lower edge. Held, the bead swells into a clear glass lens (44 x 42 px) drawn with light
  only, and springs back.
- **Selected route card.** The lens has one accent outline (1.5 px). Its inner reflex is a faint,
  soft glow along the top (22 %, blurred) instead of a 2 px ring beside the outline, which made the
  rim look doubled at the top and left.
- **One right inner edge.** In every panel the Change button, the selects, the switches and the row
  dividers end on the same line, `--inset` (12 px) inside the panel's right edge.
- **Concentric shapes.** Section panels 28 = route card 20 + 8 = keycap 14 + 14; route card 20 =
  radio 12 + 8; dictation bar 28 = lens 20 + 8 = state chip 14 + 14; switch track 16 = bead 13 + 3.
  The settings window's corners are DWM's 8 px; the bar has no DWM corners, its region is the
  capsule.
- **Kept from the earlier nodes:** controls stay native (radios, `role="switch"` checkboxes,
  `<select>`), focus rings stay visible (2 px white, every one sits on a panel or the sheet), the
  shortcut keys stay on one line with the Change button (keycaps step down 20, 17, 15 px), live text
  longer than the bar starts with a leading ellipsis and a whole word (b8; before, the cut start
  showed no sign of it; only a single word longer than the whole line still fades on the left), the bar's window is clipped to
  the capsule (`overlay.rs`, `SetWindowRgn`), the error slab takes four lines (three plus two for
  the untyped text), the footer status is clamped to three lines.
- **Motion budget.** Nothing animates at rest. Switches that start on do not slide on when the
  window opens (the form is styled while still inert). `prefers-reduced-motion` turns every
  transition and animation off, places the route lens at once and keeps pressed glass at its size.

## Readability over any background (R-25)

The real window cannot know what is behind it, so text must stay legible over the worst desktop: a
white window. Legibility comes from local glass (the panels, the bars, the bar's text band) and the
shadow under text, not from a dark tint over the whole window.

**Method: measured on rendered pixels** (`.harness/runs/2026-12-04-ui-polish/preview/pixels.py`,
run by `preview.py` with every full run; from the prototype's `tools/shoot.py`).

- Three simulated desktops behind the window (`preview/desktops.py`): a white documentation page,
  the owner's wallpaper (filled as on his screen, the settings window over the sun where it opens),
  and a dark code editor; the bar also over the prototype's busy page. Each is the region behind the
  window, laid under the page.
  - Settings window: the region blurred by a 24 px Gaussian (the real blur radius is not
    measured), then an **approximation** of the grey acrylic: the luminosity of the tint colour
    rgb 0x70 at weight 0.95 (the acrylic's luminosity layer, W3C "luminosity" blend), then the tint
    at 0x0C on top. DWM's noise texture is not modelled. Calibrated on the real window: the open
    sheet beside the panels reads rgb 103 in the preview and 102 on the real screen over the white
    page, and about the same luminosity (101) over the wallpaper. Over a dark desktop the model is
    not measured; it shows the backdrop much lighter than the desktop, the harder case for light
    text. The state indicators (`preview/contrast.py`) use the same approximation over a white page
    (rgb 119) instead of the white page itself.
  - Dictation bar: the region sharp, as it is, because the bar has no OS blur.
- Every state of both windows (all AC-06 states plus hover, pressed, selected, the route lens
  mid-slide and the held switch) is rendered at 560 x 760 @1.25 (settings top, bottom and scrolled
  also at 500 x 600 @1.5) over each desktop, in English and German, twice: as it is, and with every
  text transparent (layout, shadows under text and all glass unchanged).
- For each visible text line box the text colour (blended by its alpha and its ancestors'
  opacity) is compared with **every pixel of the second render inside that box**; the line's value
  is its worst pixel (WCAG 2.1 ratio). Floor 4.5:1 for every text, also large text. A second figure
  uses only the pixels the glyphs cover. Not counted: text inside the soft fade at the top and bottom
  edge of the settings scroll area (it fades out there on purpose; before b8, text under the bars), text
  clipped away by a line clamp, the screen-reader-only announcement, the disabled microphone select
  while it loads (WCAG 1.4.3 exempts disabled controls).

**On the real screen** (measured by the controller on 2026-12-04 on the release build, build 26300,
on screen pixels of the real windows, the same box measure):

| Window | Desktop behind | Worst text |
| --- | --- | --- |
| settings (grey tint 0x0C, sheet, panel and card at 0.7) | owner's wallpaper and a white text page | 6.86:1, no text below 4.5:1 |
| dictation bar (no OS blur, dense capsule) | owner's wallpaper and a white text page | above 10:1 |

With the sheet, panel and card tints at 0.35 or less, "Quit Transcribber" in the footer fell below
4.5:1 on the real screen; that is why they stay at 0.7.

**In the preview**, worst case per window and desktop (box measure, b8, 2026-12-04, one sheet
without bars; settings over the acrylic approximation, the bar over the sharp desktop):

| Window | Desktop behind | Worst text (box) | Its glyphs | Where |
| --- | --- | --- | --- | --- |
| settings | white page | 4.79:1 | 5.73:1 | clamped long error in the footer status, directly on the sheet, English, 560 x 760 @1.25 |
| settings | wallpaper (sun behind the window) | 4.69:1 | 5.59:1 | clamped long error in the footer status, directly on the sheet, English, 560 x 760 @1.25 |
| settings | dark code editor | 5.31:1 | 6.41:1 | clamped long error in the footer status, directly on the sheet, English, 560 x 760 @1.25 |
| dictation bar | white page | 10.23:1 | 11.41:1 | error message "Windows blocked typing. If the app you dictate into ...", 120 px slab |
| dictation bar | busy page | 10.23:1 | 11.41:1 | error message "Windows blocked typing. If the app you dictate into ...", 120 px slab |
| dictation bar | wallpaper | 11.87:1 | 12.44:1 | error message "Windows blocked typing. If the app you dictate into ...", 120 px slab |
| dictation bar | dark code editor | 10.67:1 | 13.33:1 | error message "Claude Code stopped transcribing ...", clamped, 120 px slab |

5556 text lines in 286 measured renders (both languages, every state including hover, pressed,
selected, the lens mid-slide and the held switch); none below 4.5:1. The lowest values are now the
texts that sit directly on the sheet in the footer and title bar (the brand "Transcribber" came out
at 3.8:1 under the sheet's white sheen before the soft edge tint was added, at 4.9 to 5.5:1 with
it). The b7 figures with the dark bars (settings worst 5.60:1) and the real-screen figures above
are from before b8; the real window with one sheet is measured by the controller after the release
build.

State indicators (3:1), computed from `ui/tokens.css` over the acrylic approximation in front of a
white page (rgb 119; `preview/contrast.py`):

| State indicator (white page behind) | Ratio |
| --- | --- |
| switch on: bead (darker end) vs its dark ring on the lit track | 3.96:1 |
| switch off: bead (darker end) vs track on the panel | 3.46:1 |
| chosen route: check mark vs radio (darker end) | 4.64:1 |
| focus ring vs the brightest panel surface (band and hover) | 4.47:1 |

Since b8 the switch tracks are translucent glass with a light top band, so every stop of the track,
with and without the band, is composited over the panel and the worst pair is reported (before b8
the values were 4.75:1 and 5.18:1 on the opaque track and the well). The accent fills come on top
as colour cues, not relied on: lit track (its weakest stop) vs panel 1.70:1, lit vs unlit track
(closest stops) 1.57:1; the on state reads by its hue and the bead's position.

- Primary text is white (#ffffff); secondary #ececf1; errors #ffd3cc (errors always carry text).
  Hierarchy between primary and secondary text comes from size and weight.
- Over dark desktops (code editors, terminals: the usual case) every value only gets higher.
- The unfixed port of prototype A missed the floor on the same measure: worst 1.31:1 over the white
  page (the hotkey message on the open sheet), 2.03:1 for a section title; 802 lines below 4.5:1 in
  English alone. Moving every text onto a panel, panels from 40-46 % to 56-60 %, the bars to
  52-62 %, slightly darker control text lines and a weaker press glow brought every line above it.

## Tokens and reasons (R-31)

| Decision | Value | Reason |
| --- | --- | --- |
| Theme | Live glass: the desktop shows through, light sheet, smoky panels under the text, white text | The owner chose prototype A (2026-12-04). Text stays light on local shade, so the window does not flash next to terminals and dark editors (R-21), without a dark sheet. |
| Accent | #ff6a3d signal orange (lighter #ff7d55 at the top of lit glass, #e04e22 at the bottom of the lens) | Means "live / recording / chosen"; distinct from Windows blue so it never reads as a system control. Used for the chosen route, switches that are on, the five-bar mark and meter, and the keycaps and cancel button while a shortcut is being recorded. |
| Error | #ffd3cc | Warm red that keeps 4.5:1 on the pixels over a white window; errors also always carry text. |
| OK state | #96e6bd | Only for the meter of a dictation that finished without error (signed in is a neutral word, spec D2). |
| Type | Segoe UI Variable (Display for the hotkey, Text for the rest) | Native Windows 11 voice, zero load time, matches the shell the app lives in. |
| Radius | settings window 8 (DWM), section panels 28, route cards 20, keycaps 14, radio 12, controls and chips full capsules, bar 28 (its window region; DWM rounding off) | Concentric (see Material); capsules and rounded keys are the Liquid Glass control shapes. |
| Glass | sheet 14 to 20 % (rgb 14, 16, 22) with a 12 % white sheen from the upper left and a soft extra tint toward the edges (24 % at the top, 22 % at the bottom, each fading out over 96 px); section panels 39 to 42 % (rgb 8, 10, 16); route cards 8 to 13 % on their panel; title bar and footer: none of their own (on the sheet); dictation bar 90 / 95 / 95 / 92 % (rgb 10, 12, 18; error slab the same; at 82 to 92 % a white page still read through faintly in the real app) under a 10 % white sheen; switch tracks: off 20 to 32 % black, on accent 84 to 90 %, both with a 12 % white top band; controls clear (13 % white top band, 12 to 14 % black across the text line); rim ring 78 / 16 / 34 % white (top / sides / bottom); top band 16 % white | Light enough that the desktop stays present behind the settings window, as in prototype A; every text sits on local tint, measured on the real screen over a white page and the wallpaper (see Readability). The bar has no blur behind it, so its fill is dense enough that text behind it does not read through. |
| Blur | DWM accent-policy acrylic for the settings window only, set from Rust (stays on while inactive; tint 0x0C over grey rgb 0x70, alpha at least 0x06); none for the dictation bar (the owner chose the capsule without OS blur, 2026-12-04); no CSS `backdrop-filter` anywhere | A grey tint keeps the window as light as prototype A, a dark one renders near black. The acrylic ignores the bar's capsule region, so it would draw a rectangle around the capsule. `backdrop-filter` does not blur in the transparent WebView2 window (it only dims), so nothing relies on it. |
| Shadow | a soft dark shadow under every text (`--halo`); short drop shadows under glass objects; the warm accent shadow under the route lens and a lit switch; no shadow or rim under the title bar or over the footer; the system shadow of the settings window; no window shadow for the bar (`"shadow": false`, no DWM border or rounding) | Shadows show what floats and keep text apart from whatever is behind. The bar's DWM shadow drew white fringes outside the capsule, so it is off; the bar's rim and dense fill separate it from other apps. |
| Spacing | 4 px base (4, 8, 12, 16, 20, 24) plus a 2 px half step between a label and its hint; 24 between section panels, 12 inset inside them, route cards 8 inside theirs | Sections separated by space, not by lines. Titles, row labels and card text line up 16 px from the panel's edge. |
| Focal point | the hotkey as large clear glass keycaps in the first panel | It is the one thing the user must remember. |
| Scrollbar | 10 px, a glass capsule thumb, no arrow buttons, inside the scroll area between the title bar and the footer, outside the edge fade | The Windows arrow buttons do not belong on glass. |
| Edge fade | `--edge-fade` 28 px, eased (zero over the last fifth): the scroll area's content fades out at its top and bottom edge where more lies beyond, growing with the distance scrolled | The title bar, the content and the footer read as one sheet (owner, 2026-12-04); content never passes under the bars. |
| Where tokens live | `ui/tokens.css` | One place for every colour, size and time, as APP.md requires. |
| Identity motif | the five-bar voice mark: tray icon, title bar, live meter in the bar's lens | One shape that means "your voice", repeated. |

## Motion (R-19)

| Motion | Purpose |
| --- | --- |
| Content of the bar fades and rises 6 px in, 160 ms, when a dictation starts | Shows that a new dictation began without a jump. The glass itself appears at once (it is the window). |
| Meter bars follow the microphone level, only while listening and while the bar is shown | Proof the microphone hears you. No frame is requested in any other state. |
| Meter wave while finishing, 5 runs of 900 ms (4.9 s) | Shows that the last sentence is still being transcribed; it ends on its own. |
| Pointer highlight on the rims and surfaces, once per frame while the pointer moves | The glass catches the light where the pointer is; nothing runs at rest. |
| A pressed button, select, route card or switch swells (1.025 to 1.045), brightens from the press point and springs back past its rest size, 560 ms | The liquid response of glass under a finger; only while pressed. |
| The route lens slides to the newly chosen card, 620 ms, stretching 1.1 x 0.95 on the way, clear while it moves | Shows where the choice went; the stretch is the liquid response. |
| Switch bead slides 560 ms with overshoot; held, it swells into a clear lens | Shows the change of state; the lens is the liquid response. |
| Content fades out at the scroll area's edges, the fade growing with the distance scrolled up to 20 px | Shows that more lies beyond an edge, without a bar over the content; it changes only while scrolling. |

`prefers-reduced-motion` (Windows "Animationseffekte" off) turns every transition and animation
off: the route lens is placed at once, pressed glass keeps its size, and the meter shows the level
in steps, at most four times a second. Nothing animates while nothing happens; switches that start
on do not slide on when the window opens.
