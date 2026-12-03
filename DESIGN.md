# DESIGN.md: Transcribber

Direction for every screen of the app. Product rules live in [APP.md](APP.md); this file only
decides how it looks and moves. Checked against antislop (miqdadbadjuber/anti-slop) on 2026-12-03.

## Owner direction (verbatim, 2026-12-03)

- „es soll so klein und schnell wie moglich sein und geil aussehen“
- „in dem geil aussehenden modernen Menü. Dann soll so ein bisschen liquidless sein“
- „Also einerseits möchten wir hier wirklich Liquid Glass haben.“
- anti-slop „ist genauso etwas, was wir nämlich nicht haben möchten beim Aussehen der Anwendung“

## Design Read

Reading this as: a Windows 11 tray utility (one settings sheet, one floating dictation pill) for a
developer who dictates into terminals, in a Liquid Glass material language, dial
ENERGY 2 / RHYTHM 1 / MOTION 2.

- ENERGY 2: it should look striking („geil“) but it is a tool that sits next to work.
- RHYTHM 1: a settings sheet is read top to bottom; predictable grouping beats variety.
- MOTION 2: transitions that explain state (overlay appears, meter follows the voice), no idle loops.

## Material: Liquid Glass

- The glass is real: Windows composes the window background (DWM acrylic for the settings sheet,
  DWM blur for the overlay), so whatever is behind the window shows through, blurred.
- Acrylic is the Windows 11 material for transient windows and stays smooth while dragging; like
  every Windows 11 backdrop it turns solid while the window is not active. The overlay is never
  active, so it uses plain blur, which stays on.
- Glass is used on exactly two surfaces: the settings sheet and the dictation pill (R-10 dose cap).
  Inner groups are tinted layers on that one sheet, never a second blur.
- Liquid look comes from light, not from more blur: a specular sheen from the top left, a bright
  rim on the top edge, a darker lower edge. Reason: that is how light reads on curved glass.
- Owner override, recorded per R-37: R-10 calls glass an accent; the owner asked for Liquid Glass as
  the look of the app. Kept, and limited to the two window surfaces above.

## Readability over any background (R-25)

The backdrop can be a white web page, and the overlay's plain blur adds no tint of its own, so
contrast is computed for a white backdrop under every layer that carries text. WCAG 2.1 formula,
computed on 2026-12-03, tint rgb(18, 18, 22) at 74 %:

| Surface under the text (white backdrop) | Result | Primary #f3f3f5 | Secondary #e2e2e8 | Error #ffd0c8 |
| --- | --- | --- | --- | --- |
| bare tint | rgb(80, 80, 83) | 7.29:1 | 6.27:1 | 5.82:1 |
| group layer (0.04) | rgb(87, 87, 89) | 6.54:1 | 5.61:1 | 5.21:1 |
| hovered switch row (0.04 + 0.025) | rgb(91, 91, 94) | 6.12:1 | 5.26:1 | 4.88:1 |
| hovered route card under the sheen (0.07 + 0.015) | rgb(94, 94, 97) | 5.80:1 | 4.98:1 | 4.63:1 |
| title under the strongest sheen (0.06) | rgb(90, 90, 93) | 6.19:1 | 5.32:1 | 4.94:1 |
| hovered button or select (0.10) | rgb(97, 97, 100) | 5.56:1 | 4.77:1 | 4.43:1 |
| overlay text under its sheen (0.06) | rgb(90, 90, 93) | 6.19:1 | 5.32:1 | 4.94:1 |

- Every combination that occurs is at least 4.5:1. The lowest is error text on a hovered route
  card (4.63:1). Buttons and selects carry primary text only (5.56:1 when hovered); the 4.43:1 in
  the error column of that row never occurs.
- Control edges (white at 58 %) reach 3.96:1 against the tint, above the 3:1 for controls.
- Over dark backgrounds (terminals, the usual case) every value only gets higher (primary
  17.47:1 over black).
- Hierarchy between primary and secondary text comes from size and weight, because a darker grey
  would fail the worst case.

## Tokens and reasons (R-31)

| Decision | Value | Reason |
| --- | --- | --- |
| Theme | dark only | Used next to terminals and dark editors; a light sheet would flash in that context (R-21). |
| Accent | #ff6a3d signal orange | Means "live / recording"; distinct from Windows blue so it never reads as a system control. Used for the selected route, switches that are on, the five-bar mark and meter, and the outline of the hotkey keys and of the "Abbrechen" button while a hotkey is being recorded. |
| Error | #ffd0c8 | Warm red that keeps 4.5:1 in the worst case; errors also always carry text. |
| OK state | #96e6bd | Only for "logged in", next to the words that say so, and for the meter of a dictation that finished without error. |
| Type | Segoe UI Variable (Display for the hotkey and title, Text for the rest) | Native Windows 11 voice, zero load time, matches the shell the app lives in. |
| Radius | window 8 (DWM), groups 12, controls 8, keycaps 8, switch 12 (full pill at 24 high) | Larger radius = larger container; controls stay visibly rectangular (R-11). |
| Shadow | the overlay's DWM window shadow; a 2 px base under each keycap | The pill floats above other apps and must separate from them; the keycap base makes it read as a key you press. The sheet relies on the system window shadow only (R-12). |
| Spacing | 4 px base (4, 8, 12, 16, 24) plus a 2 px half step between a label and its hint; 24 between sections, 12 to 16 inside groups | Sections separated by space, not by lines. The 2 to 3 px gaps inside the five-bar mark belong to the mark, not to the layout. |
| Focal point | the hotkey as large glass keycaps at the top | It is the one thing the user must remember. |
| Where tokens live | `ui/tokens.css` | One place for every colour, size and time, as APP.md requires. |
| Identity motif | the five-bar voice mark: tray icon, title bar, live meter in the overlay | One shape that means "your voice", repeated. |

## Motion (R-19)

| Motion | Purpose |
| --- | --- |
| Content of the pill fades and rises 6 px in, 160 ms, when a dictation starts | Shows that a new dictation began without a jump. The glass itself appears at once (it is the window). |
| Meter bars follow the microphone level, only while listening | Proof the microphone hears you. No frame is requested in any other state. |
| Meter wave while finishing, 5 runs of 900 ms (4.9 s) | Shows that the last sentence is still being transcribed; it ends on its own. |
| Switch knob slide, 160 ms | Shows the change of state. |

`prefers-reduced-motion` (Windows "Animationseffekte" off) turns every transition and animation
off; the meter then shows the level in steps, at most four times a second.
