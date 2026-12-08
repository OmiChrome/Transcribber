# Provenance of generated and third-party content

APP.md („Herkunft festhalten“): every generated or third-party content the app uses is listed here
with its tool or source, model, prompt or template, date, chosen variant and licence.

## Provider marks (settings window, route switcher)

Inlined as SVG path data in `ui/settings.html` (symbols `mark-claude` and `mark-codex`); only the
path data was taken, the colour comes from `ui/tokens.css`. Fetched on 2026-12-05 with `curl` from
Wikimedia Commons; licence fields read from the Commons API (`prop=imageinfo&iiprop=extmetadata`)
on the same day. Both are trademarks of their owners; they appear here only to name the route
the user chooses, in an internal tool (APP.md, „Kennzeichnung“: checked again before any
distribution).

| Mark | Used for | Source file page | Licence (Commons metadata) | Note |
| --- | --- | --- | --- | --- |
| Claude symbol (spark) | Segment and route row „Claude Code“ | https://commons.wikimedia.org/wiki/File:Claude_AI_symbol.svg | CC0 (Creative Commons Zero, public domain dedication) | Trademark of Anthropic |
| OpenAI mark (knot) | Segment and route row „Codex“ | https://commons.wikimedia.org/wiki/File:ChatGPT-Logo.svg | Public domain; restriction: trademarked | Trademark of OpenAI |

## App and tray icon

| Content | File | Source | Licence |
| --- | --- | --- | --- |
| App and tray icon | `src-tauri/icons/icon.ico` | [OFFEN: Herkunft des App- und Tray-Symbols; seit dem ersten Commit 04b0675 im Repository, Werkzeug, Prompt und Datum nicht festgehalten] | [OFFEN] |
| Tray state icons (ready, recording) | none; painted at runtime by `src-tauri/src/tray.rs` | Recoloured from `icon.ico` (2026-12-07), colours in DESIGN.md („Tray icon“); finishing shows `icon.ico` unchanged | Same as `icon.ico` |
