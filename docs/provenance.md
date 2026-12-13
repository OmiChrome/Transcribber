# Provenance of generated and third-party content

APP.md („Herkunft festhalten“): every generated or third-party content the app uses is listed here
with its tool or source, model, prompt or template, date, chosen variant and licence.

## Provider marks (settings window, route switcher)

Inlined as SVG path data in `ui/settings.html` (symbols `mark-claude` and `mark-codex`); only the
path data was taken, the colour comes from `ui/tokens.css`. Fetched on 2026-12-05 with `curl` from
Wikimedia Commons; licence fields read from the Commons API (`prop=imageinfo&iiprop=extmetadata`)
on the same day. Both are trademarks of their owners; they appear here only to name the route the user chooses.

| Mark | Used for | Source file page | Licence (Commons metadata) | Note |
| --- | --- | --- | --- | --- |
| Claude symbol (spark) | Segment and route row „Claude Code“ | https://commons.wikimedia.org/wiki/File:Claude_AI_symbol.svg | CC0 (Creative Commons Zero, public domain dedication) | Trademark of Anthropic |
| OpenAI mark (knot) | Segment and route row „Codex“ | https://commons.wikimedia.org/wiki/File:ChatGPT-Logo.svg | Public domain; restriction: trademarked | Trademark of OpenAI |

## App and tray icon

| Content | File | Source | Licence |
| --- | --- | --- | --- |
| App and tray icon | `src-tauri/icons/icon.ico` | [OFFEN: origin of the app and tray icon; in the repository since the first commit, tool, prompt and date not recorded] | [OFFEN] |
| Tray state icons (ready, recording) | none; painted at runtime by `src-tauri/src/tray.rs` | Recoloured from `icon.ico` (2026-12-07), colours in DESIGN.md („Tray icon“); finishing shows `icon.ico` unchanged | Same as `icon.ico` |

## README and social preview images

| Content | File | Source | Licence |
| --- | --- | --- | --- |
| Settings window, Claude and Codex route; dictation pill | `docs/screenshots/settings.png`, `docs/screenshots/dictation-bar.png` and the two windows and the pill in `docs/screenshots/hero.png` | Rendered on 2026-12-13 from `ui/` of this repository in Microsoft Edge (Playwright, device scale 2) with a mocked Tauri bridge (sample settings, sample microphones, both routes signed in, a sample sentence in the pill); no real sign-in, microphone or user data | Same as the repository, except the Claude and OpenAI marks, which are trademarks of their owners |
| Hero composition and social preview | `docs/screenshots/hero.png`, `docs/social-preview.png` | Composed on 2026-12-13 with Pillow from the renders above: dark background with soft orange and green light, rounded corners, shadows; title and tagline set in the system font Segoe UI | Same as the repository, except the Claude and OpenAI marks, which are trademarks of their owners |
