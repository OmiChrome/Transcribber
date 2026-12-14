# Provenance of generated and third-party content

APP.md („Herkunft festhalten“): every generated or third-party content the app uses is listed here
with its tool or source, model, prompt or template, date, chosen variant and licence.

## Route glyph (settings window, route switcher)

Both symbols `mark-claude` and `mark-codex` in `ui/settings.html` hold the same neutral glyph, a
terminal prompt: a chevron „>“ followed by an underscore „_“, two filled SVG paths on a 24 x 24 grid.
Drawn for this project on 2026-12-13 by Claude Code (model claude-opus-5-5), written directly as
SVG path data from the description in spec 2026-12-13c (D1); no image tool, template or source
image. Its colour comes from `ui/tokens.css`. Licence: the same as the repository (Apache
License 2.0).

The Claude and OpenAI marks that the route switcher and the route row showed from 2026-12-05 were
removed on 2026-12-13 (owner's decision, spec 2026-12-13c); their path data is no longer in the
repository's files.

## App and tray icon

| Content | File | Source | Licence |
| --- | --- | --- | --- |
| App and tray icon | `src-tauri/icons/icon.ico` | [OFFEN: origin of the app and tray icon; in the repository since the first commit, tool, prompt and date not recorded] | [OFFEN] |
| Tray state icons (ready, recording) | none; painted at runtime by `src-tauri/src/tray.rs` | Recoloured from `icon.ico` (2026-12-07), colours in DESIGN.md („Tray icon“); finishing shows `icon.ico` unchanged | Same as `icon.ico` |

## README and social preview images

| Content | File | Source | Licence |
| --- | --- | --- | --- |
| Settings window, Claude and Codex route; dictation pill | `docs/screenshots/settings.png`, `docs/screenshots/dictation-bar.png` and the two windows and the pill in `docs/screenshots/hero.png` | Rendered on 2026-12-13 from `ui/` of this repository in Microsoft Edge (Playwright, device scale 2) with a mocked Tauri bridge (sample settings, sample microphones, both routes signed in, a sample sentence in the pill); no real sign-in, microphone or user data | Same as the repository |
| Hero composition | `docs/screenshots/hero.png` | Composed on 2026-12-13 with Pillow from the renders above: dark background with soft orange and green light, rounded corners, shadows; title and tagline set in the system font Segoe UI | Same as the repository |
| Social preview | `docs/social-preview.png` | Composed on 2026-12-13 as an HTML poster rendered in Microsoft Edge (Playwright): a flat field in the orange of the app icon, the name and text set in the Windows 11 system font Segoe UI Variable, a render of the dictation pill from `ui/overlay.*` with a mocked Tauri bridge and a sample sentence, and the keycap style of `ui/settings.css`; no real sign-in, microphone or user data | Same as the repository |
| Demo film | `docs/demo.webp` | Staged on 2026-12-14, not a screen recording: HTML scenes (a terminal on a light paper ground, keycaps in the style of `ui/settings.css`, captions and an orange end card) rendered frame by frame on a virtual clock in Microsoft Edge (Playwright), with a virtual camera, tilt, depth of field, spring animations and motion blur written for this film, and encoded as an animated WebP with Pillow. The dictation pill is the real `ui/overlay.*`, fed with scripted events through a mocked Tauri bridge; the sentences are scripted and the voice levels are a generated curve. Fonts: Segoe UI Variable (Windows system font) and Cascadia Mono (SIL OFL 1.1). No recording, microphone, sign-in, user data or audio | Same as the repository |
