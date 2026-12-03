# Transcribber

Windows tray app for dictation. Press the hotkey, speak, press it again: the text is typed into
the focused window (terminal, browser, editor). Binding rules and decisions: [APP.md](APP.md).

## Routes

| Route | Transport | Live behaviour | Login used (read-only) |
| --- | --- | --- | --- |
| Claude Code | WebSocket `api.anthropic.com/api/ws/speech_to_text/voice_stream` | word by word in the overlay, each finished utterance typed | `~/.claude/.credentials.json` |
| Codex | HTTP `chatgpt.com/backend-api/transcribe` per sentence (cut at speech pauses) | each sentence typed when its request returns | `~/.codex/auth.json` |

Both are private endpoints of the respective CLIs, verified on 2026-12-03
([research](docs/research/2026-12-03-transcription-endpoints.md)). The app never writes or
refreshes the login files; if a token has expired, open Claude Code or Codex once.

## Build and run

```powershell
cd src-tauri
cargo build --release          # target/release/transcribber.exe, no installer
cargo test                     # unit tests
$env:TRANSCRIBBER_TEST_WAV = "<16 kHz mono PCM16 wav>"
cargo test -- --ignored live_  # end-to-end against both real routes
.\target\release\transcribber.exe --dry-run   # everything runs, nothing is typed, Enter never pressed
```

No Node or npm step: the UI is plain HTML/CSS/JS in `ui/`. Look and motion follow
[DESIGN.md](DESIGN.md).

## Behaviour worth knowing

- **Hotkey:** any single key (F9, Pause, Numpad0, …) or combination. While the settings window
  records a new one, the old hotkey is released and comes back on Esc, on losing focus or when
  the window closes.
- **Target window:** text is only typed into the window that was active when the dictation
  started. If another window comes to the front, typing pauses and catches up when the target
  is active again; otherwise the overlay shows the text that was not typed. Enter is pressed only
  when the target window is active.
- **One instance:** starting the exe again opens the settings of the running app.
- **Autostart:** `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Transcribber`, switched in
  the settings (default on). Release builds point it at their own exe on every start; debug
  builds never touch it.

## Code map

| File | Responsibility |
| --- | --- |
| `src-tauri/src/main.rs` | tray, windows, commands, hotkey registration |
| `src-tauri/src/session.rs` | one dictation: state machine, typing, Enter, overlay updates |
| `src-tauri/src/audio.rs` | microphone capture (cpal), downmix, resample to 16 kHz PCM16 |
| `src-tauri/src/providers/claude.rs` | Claude voice stream client |
| `src-tauri/src/providers/codex.rs` | pause segmenter, WAV encoding, ordered Codex requests |
| `src-tauri/src/inject.rs` | SendInput unicode typing, Enter, waiting for released modifiers |
| `src-tauri/src/overlay.rs` | non-activating overlay window, placement on the active monitor |
| `src-tauri/src/chrome.rs` | DWM rounded corners for the undecorated windows |
| `src-tauri/src/autostart.rs` | the Run registry value |
| `src-tauri/src/auth.rs` | reading the CLI tokens |
| `src-tauri/src/settings.rs` | settings JSON in `%APPDATA%\local.transcribber.app` |

## Known limits

- Typing into a window that runs as administrator is blocked by Windows (UIPI) unless
  Transcribber also runs elevated.
- A global hotkey takes the key away from every other app; a single letter key then no longer
  types that letter anywhere.
- Windows 11 shows the acrylic of the settings window only while it is active; inactive windows
  get a solid background (system behaviour).
