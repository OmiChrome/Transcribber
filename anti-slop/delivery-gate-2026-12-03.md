# antislop delivery gate (2026-12-03)

Follow-up to [audit-001](audit-001-2026-12-03.md). Scope: settings window and dictation overlay
after the Liquid Glass redesign. Mode: after. Fixes by the author; findings found and the fixes
checked by two independent read-only reviewers (anti-slop audit, then a verification pass).

## Audit-001 findings

| # | Rule | Status | Evidence |
| --- | --- | --- | --- |
| 1 | R-37 | fixed | [DESIGN.md](../DESIGN.md): owner direction, Design Read, dials, reasons |
| 2 | R-26, R-39 | fixed | "Ändern" button, live preview of held keys, inline message next to the hotkey (ui/settings.html, ui/settings.js); CDP run below |
| 3 | R-35 | fixed | click-through below |
| 4 | R-39 | fixed | native radio inputs with arrow-key navigation (CDP: ArrowLeft switched Codex to Claude); pointer, hover and active states on every control |
| 5 | R-27 | fixed | microphone loading, empty, disconnected and read-error states; login check error state (Promise.allSettled) |
| 6 | R-25 | fixed | contrast table for every text/layer pair over a white backdrop in DESIGN.md, lowest 4.63:1 |
| 7 | R-10 | fixed, owner override | glass on exactly two surfaces (acrylic sheet, blurred pill), no backdrop-filter in ui/ |
| 8 | R-19 | fixed | meter frames only while listening; wave 5 runs, 4.86 s; reduced motion turns all motion off |
| 9 | R-12 | fixed | overlay window shadow and keycap base, both with a reason in DESIGN.md |
| 10 | R-21 | fixed | reason for dark only in DESIGN.md |
| 11 | R-31 | fixed | token table with reasons; all tokens in ui/tokens.css |
| 12 | R-20 | fixed | five-bar mark in tray icon, title bar and overlay meter |

## Gate checks

| Check | Result | Evidence |
| --- | --- | --- |
| Design direction declared | PASS | DESIGN.md "Design Read" |
| R-25 contrast | PASS | DESIGN.md table, recomputed by the verifier (7.30 and 4.63 match) |
| R-27 states | PASS | settings.js refreshEnvironment, microphoneHint; overlay errors name the cause and the next step ("bitte dort neu diktieren") |
| R-32 keyboard and focus | PASS | Tab, Shift+Tab, Enter and Space keep working while a hotkey is recorded; Esc cancels; visible focus ring |
| R-39 semantics | PASS | native inputs, role status/alert by message kind, overlay main and alert region |
| R-19 motion | PASS | every motion has a written purpose; no endless loop |
| R-02 em dash | PASS | no em dash in ui/ or src-tauri/src (grep) |
| Status dots | PASS | dot marks the real login state next to its words |
| Typography | PASS | Segoe UI Variable Text and Display, no web fonts |

## Click-through (CDP into the WebView only, 2026-12-03)

Hotkey: start and cancel with Esc; held Shift previewed; invalid key rejected with a message;
single keys Pause and F24 saved and registered; click on another control ends the recording;
Enter on the focused "Abbrechen" ends it; Tab moves on; closing the window mid-recording
restores the hotkey. Routes by click and arrow key, language, microphone, both switches,
autostart on and off (Run value removed and written again). Second start opens the running
app's settings; a second start with --dry-run shows the warning. "Transcribber beenden" quits.
Overlay states rendered: placeholder, live text with recognition in progress, long line with
left fade and target notice, error.

## Not checked

- DWM rendering over a white page (contrast is computed, not measured on screen).
- The real 112 px error view with a long untyped text; 150 % display scaling.
- Shell window class names of the transient surfaces on every Windows build.
