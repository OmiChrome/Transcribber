# Transcribber

Transcribber is a small Windows tray app for dictation. Press a shortcut, talk, and press it again. What you said is typed into the window you started in: a terminal, a browser, an editor or a chat box. It types like a keyboard does, so that window keeps the focus and nothing is pasted. The clipboard stays untouched unless you turn on "Copy to clipboard".

<p align="center">
  <img src="docs/screenshots/dictation-bar.png" width="640" alt="The dictation pill at the bottom of the screen while Claude listens: level bars, recognised words in bold, words still being recognised in grey">
</p>

Transcribber has no speech recognition of its own. It sends your voice to one of two services you are probably signed in to already:

| Route | How the text arrives | Sign-in it borrows |
| --- | --- | --- |
| Claude Code ("Live") | Words appear in the pill while you speak and are typed word by word. About a second after each sentence ends, Claude reworks that sentence and Transcribber corrects it with Backspace while you keep talking. Or choose "Sentence by sentence": each sentence is typed once, in one piece, when Claude has finished it. | Claude Code, signed in with a Claude.ai account |
| Codex ("After each pause") | Your speech is cut at pauses (about 0.7 seconds of silence, at the latest every 25 seconds). Each section is typed once Codex has recognised it and is never changed afterwards. | Codex CLI, signed in with ChatGPT |

The app speaks English or German. It starts in German if Windows is in German, otherwise in English, and you can switch it under "App language"; the change applies at once. For the Claude route you choose the dictation language: German (the default), English, French, Spanish, Italian, Dutch, Polish, Portuguese or Turkish. The Codex route detects the language by itself.

## Install

You need Windows 11 (64-bit), a microphone, and Claude Code or the Codex CLI installed and signed in (see [Sign-in](#sign-in)).

1. Download `Transcribber_<version>_x64-setup.exe` from the [latest release](../../releases/latest). While the repository is private, you need to be given access first.
2. Run it. It installs into `%LOCALAPPDATA%\Transcribber` for your Windows user only, adds a Start menu and a desktop shortcut, and does not ask for admin rights. The installer is not code-signed yet, so SmartScreen may stop it: click "More info", then "Run anyway".
3. Transcribber starts in the tray, the icons next to the clock. If you don't see it there, click the small "^" arrow. The settings window opens by itself at every start until you have changed a setting once, and whenever a shortcut could not be registered.

In the settings window you pick the route (at the bottom; Claude Code is the default), the microphone (the Windows default unless you choose one) and the shortcut. The default shortcut is Ctrl+Shift+Space (on a German keyboard: Strg+Umschalt+Leertaste).

<p align="center">
  <img src="docs/screenshots/settings.png" width="420" alt="The settings window in the Claude Code colour, in English: dictation shortcut, sign-in status, microphone and dictation language, a second key with its own microphone, the three typing switches, app language, start with Windows, and the route switcher (Claude Code or Codex) at the bottom">
</p>

To update, run the installer of the newer release. Your settings and autostart stay as they are.

### Let an AI agent install it

Paste this into Claude Code, Codex or any other agent that can run commands on your PC:

```text
Install the Windows app Transcribber from the private GitHub repository maystudios/Transcribber on this PC. Use PowerShell. Go step by step; if a step fails, stop and tell me what went wrong.

1. Check that this PC runs 64-bit Windows 11.
2. Check that the GitHub CLI is installed and can read the repository: gh repo view maystudios/Transcribber. If it cannot, tell me what is missing (install gh, run gh auth login, or ask the owner for access) and stop.
3. Download the newest release into a new, empty folder:
   $dir = Join-Path $env:TEMP ("transcribber-setup-" + (Get-Date -Format yyyyMMddHHmmss))
   gh release download --repo maystudios/Transcribber --pattern "*-setup.exe" --pattern "SHA256SUMS.txt" --dir $dir
4. Compare the SHA-256 of the setup exe (Get-FileHash) with its line in SHA256SUMS.txt. Stop if they differ.
5. Install silently for the current user, wait until it is done and check the exit code (0 means success):
   $p = Start-Process -FilePath "<path of the setup exe>" -ArgumentList "/S" -Wait -PassThru; $p.ExitCode
6. Check only whether the sign-in files exist. Do not open, print, copy or change them, they contain tokens:
   Claude route: Join-Path $env:USERPROFILE ".claude\.credentials.json"  (or ".credentials.json" in $env:CLAUDE_CONFIG_DIR if that is set)
   Codex route:  Join-Path $env:USERPROFILE ".codex\auth.json"  (or "auth.json" in $env:CODEX_HOME if that is set)
   If neither exists, tell me to sign in to one of them: in a terminal run "claude" and then "/login", or run "codex login". Do not sign in for me.
7. Start "$env:LOCALAPPDATA\Transcribber\transcribber.exe". It goes to the tray and opens its settings window.
8. Do not test it by pressing keys, typing or clicking in other windows. Instead tell me: choose the route and microphone in the settings window, then press Ctrl+Shift+Space in any window, speak, and press Ctrl+Shift+Space again.
```

## Sign-in

Transcribber reads the sign-in token of the CLI you already use. It never changes these files, and it only sends the token to the service it belongs to.

For the Claude route, install [Claude Code](https://claude.com/claude-code). Then open a terminal, run `claude`, type `/login` and sign in with your Claude.ai account. Transcribber reads `%USERPROFILE%\.claude\.credentials.json` (or the folder in `CLAUDE_CONFIG_DIR`).

For the Codex route, install the [Codex CLI](https://github.com/openai/codex). Then open a terminal and run `codex login` with your ChatGPT account. Transcribber reads `%USERPROFILE%\.codex\auth.json` (or the folder in `CODEX_HOME`).

Next to each route, the settings window shows whether a sign-in was found. Tokens expire after a while, and Transcribber does not renew them. If a dictation fails because the sign-in expired, open Claude Code or Codex once and it renews the token.

## Using it

Click into the window you want to write in, press the shortcut and talk. Press it again when you are done. The pill at the bottom of the screen shows the level of your voice, the recognised text and what is happening ("Listening", "Finishing", "Done" or an error). It never takes the focus and disappears shortly after the text is typed. You can switch it off under "Pill while dictating".

### The shortcut

Click "Change" and press the new shortcut; Esc cancels. It can be a combination or a single key such as F9, Pause or Numpad 0. Other apps no longer receive it while Transcribber runs, so a single key stops doing its normal job everywhere; pick one you never type with. Enter or Numpad Enter alone can't be the shortcut while "Press Enter when done" is on. If Windows or another app already uses a shortcut, the settings window says so and you choose another one.

### A second key with another microphone

You can add a second key that records from another microphone, for example a headset next to your desk microphone. Set it under "Second key" and choose its microphone right below it. Each key starts the same dictation with its own microphone; the route, the dictation language and the switches are the same for both. While a dictation runs, either key stops it. The second key follows the same rules as the first and has to be different from it. "Remove" clears it; it is not set until you choose one. Starting from the tray menu uses the first key's microphone.

### Which window gets the text

Text only goes into the window that was active when you pressed the shortcut. If you start from the tray menu or the settings window, the pill says "Click into a text field", and the first other window you switch to gets the text. If you switch to another window, typing pauses and catches up once you are back. After you stop, Transcribber waits up to 10 seconds for you to return ("Switch back to the window"); either shortcut or the tray menu ends the wait. If some text could not be typed, the pill shows the end of it for a few seconds.

### Typing while you speak

On the Claude route with "Type while speaking" on, Transcribber gives each sentence its own connection to Claude. When you pause after a sentence (from about 0.3 seconds), it waits up to a second for Claude to mark the sentence end with a full stop, question mark or exclamation mark, and then asks Claude for its final version of that sentence while you go on talking. Claude's final version can differ from the first guess: joined words split up, a misheard word fixed, numbers written differently, a phrase you corrected yourself dropped. In tests with synthetic speech, a sentence's final version arrived about a second after the sentence ended (median 1.0 seconds). The setting "Type" chooses what happens until then:

- "Word by word" (the default): each word is typed as soon as Claude recognises it, a median of 0.7 seconds after it was spoken in those tests. When the sentence's final version arrives, Transcribber deletes back with Backspace to the first character that differs and types the rest of that sentence. Only the last sentence is corrected, so at most a sentence is retyped, and when you stop, little or nothing is left to correct.
- "Sentence by sentence": nothing is typed while a sentence is still open; each sentence is typed once, in one piece, when its final version arrives. No Backspace is sent.

At the end the window holds exactly Claude's final sentences, before Enter is pressed and the text is copied. Because Claude sees one sentence at a time, it cannot fix something across a sentence border. Speech without any pause of 0.3 seconds stays one sentence until the next pause or the stop, and a hesitation pause that Claude marks with a full stop starts a new sentence.

Backspace waits while Ctrl, Alt, Shift or Win is held, because Ctrl+Backspace would delete whole words. If such a key stays pressed, the correction is not typed and the pill says so; correct the text yourself then. Backspace only goes to the window you started in, and only as often as the changed part of this dictation's own text needs. It is sent at the cursor, so leave the cursor where it is until the pill says "Done".

On the Codex route each section is typed once it is recognised and is never corrected; "Type" does not apply there. With "Type while speaking" off, both routes type everything once, when you stop; on the Claude route Claude then reworks the whole dictation at once, with the full context.

### Switches

| Switch | What it does |
| --- | --- |
| "Type while speaking" ("Beim Sprechen tippen") | On by default. Claude route: typed sentence by sentence while you speak, as "Type" says. Codex route: each section is typed once it is recognised. Off: everything is typed once, when you stop. |
| "Type" ("Tippen") | Claude route with "Type while speaking" on. "Word by word" ("Wort für Wort", the default): words are typed as they are recognised and each sentence is corrected once Claude has finished it. "Sentence by sentence" ("Satz für Satz"): each sentence is typed once, when it is finished. Inactive otherwise. |
| "Press Enter when done" ("Zum Schluss Enter drücken") | Presses Enter after the text, which sends a chat message or runs a terminal command. Off by default. If you are in another window then, it waits for you to come back like the typing does; if you don't, Enter is not pressed and the pill says so. |
| "Copy to clipboard" ("In die Zwischenablage kopieren") | Off by default. On: when a dictation ends, after the typing and the Enter, the whole recognised text is also put into the clipboard once, including text that could not be typed. The text is still typed, never pasted. Windows may keep the copied text in its clipboard history (Win+V). If another app holds the clipboard, the pill says the text was not copied. |
| "Pill while dictating" ("Anzeige beim Diktieren") | On by default. Off: dictations run without the pill at the bottom of the screen. An error or a notice such as "Switch back to the window" still brings it up, and it then stays until that dictation ends. A change applies from the next dictation. |
| "Tray icon" ("Symbol in der Taskleiste") | On by default. Off: the icon disappears from the taskbar, also from behind the "^" arrow, and with it the tray menu. To open the settings then, start Transcribber again, for example from the Start menu. To quit Transcribber, switch the icon on again and use its menu. |
| "Start with Windows" ("Mit Windows starten") | Starts Transcribber when you sign in to Windows. On by default. |

### Keep recordings

"Keep recordings" ("Aufnahmen behalten") keeps your newest dictations on your PC, so a dictation that went wrong (a route error, text typed garbled or into the wrong window, a crash) can be listened to and read again instead of being spoken again. Choose Off ("Aus"), 1, 5, 10 or 20; the default is 5. A settings file from the first build of this option, which had an on/off switch, keeps 20 if it was on and is Off if it was off.

Each dictation leaves two files, named after the local time you pressed the shortcut, for example `2026-12-13_14-05-09.wav` and `2026-12-13_14-05-09.txt` (a second dictation in the same second gets `-2`, then `-3`):

- The WAV file holds exactly the audio Transcribber captured and sent to the route (16 kHz, mono, 16-bit, about 2 MB per minute). It is written while you speak, not at the end, and its header is brought up to date every 10 seconds of audio, so even a crash leaves a file that plays.
- The TXT file holds the whole recognised text in UTF-8, the same text "Copy to clipboard" would copy, also when the dictation ended with an error. A dictation in which nothing was recognised gets no TXT file.

Both are kept whatever happens to the dictation: a route error, nothing recognised, a lost window or a microphone that fails halfway keeps the audio up to that point. A dictation with no recognised text and less than half a second of audio, or whose microphone did not start, leaves no file.

The files are in `%LOCALAPPDATA%\local.transcribber.app\recordings`. "Open folder" ("Ordner öffnen") opens it in Explorer and creates it if it is not there yet; if that fails, the status line says what to do.

The number counts dictations, not files: after each dictation that was kept and saved completely, the files of all but the newest ones are deleted, the WAV and the TXT together, never the dictation that just ended and never one named after it. A dictation that leaves no file or could not be saved deletes nothing. After the clock was set back, dictations named after the new one stay, so the folder can hold more than the chosen number until they are the oldest. The number that counts is the one chosen when the dictation started. Other files in the folder are never touched. Lowering the number or choosing Off deletes nothing; with Off, nothing new is written and the files stay until you delete them yourself.

If a recording cannot be saved, the pill says "Recording not saved" ("Aufnahme nicht gespeichert") at the end of the dictation, unless it has to say that the text was not copied; typing, Enter and the clipboard work as with Off, and the end of the dictation waits at most 2 seconds for the recording.

When Transcribber starts, it checks the folder for WAV files of its own that a crash, a forced quit or a power loss left unfinished (their header names fewer or more samples than the file holds) and corrects the header, so they play to the last sample. It changes nothing else in them and touches no other file.

A dry run (`--dry-run`) writes, deletes and repairs no recording, whatever the setting.

### Tray

The tray icon shows whether you are dictating: grey bars when nothing runs, a red icon while it records, and the usual orange icon while the last words are still being typed. Hovering over it says the same. At its start Transcribber asks Windows to show the icon next to the clock instead of behind the "^" arrow; if you hide it under Windows Settings › Personalization › Taskbar › Other system tray icons, it stays hidden. The switch "Tray icon" in the settings removes it from the taskbar completely.

A left click on the tray icon opens the settings. The right-click menu starts and stops a dictation, opens the settings and quits the app. Closing the settings window keeps Transcribber running in the tray. Starting Transcribber a second time opens the settings of the copy that is already running.

## What leaves your PC

While you dictate, your audio goes to Anthropic (Claude route) or OpenAI (Codex route), and nowhere else. On the Codex route, OpenAI's reply says that it keeps the uploaded audio for 30 days. Transcribber itself keeps your newest dictations, as audio and text, on your PC only, and sends nothing of them anywhere: the newest 5 by default, as many as "Keep recordings" says, and none with Off (see [Keep recordings](#keep-recordings)).

On your PC it writes two folders: its settings in `%APPDATA%\local.transcribber.app` and the data of its built-in browser view (WebView2) in `%LOCALAPPDATA%\local.transcribber.app`. Apart from the `recordings` folder inside `%LOCALAPPDATA%\local.transcribber.app`, which holds the dictations "Keep recordings" keeps as WAV and TXT files, neither holds audio or dictated text. Choosing Off deletes nothing; the files stay until you delete them. With "Copy to clipboard" on, the last dictation stays in the Windows clipboard until something else is copied, and Windows may keep it in its clipboard history.

Both routes use the endpoints that Claude Code and the Codex CLI use internally for their own voice input. They are not public APIs and are not documented, so a change on either side can break a route until Transcribber is updated. Whether the terms of Anthropic and OpenAI allow this use has not been checked. The [research notes](docs/research/2026-12-03-transcription-endpoints.md) describe how the endpoints work.

## Known limits

- Windows does not let a normal app type into a window that runs as administrator. Start Transcribber as administrator too if you need that.
- Keyboard software that remaps keys can catch a key before Windows sees it. If your shortcut does nothing, try a different key.
- The pill stays on top of every app window, including other always-on-top windows. Windows still keeps the Start menu, search, the notification centre and games in exclusive fullscreen above it.
- Corrections count characters, not what you see. Some editors delete an emoji with a skin tone or a flag with a single Backspace, which can then delete a little too much.
- If you click somewhere else in the same window while a correction is being typed, the Backspaces go where the cursor now is. Wait until the pill says "Done".
- How much Claude reworks real speech has not been measured; the numbers above come from synthetic speech ([research note](docs/research/2026-12-05-claude-live-transcript.md), [one connection per sentence](docs/research/2026-12-08-claude-sentence-streams.md)). With a microphone, room noise and real hesitations, the pauses may be found differently.
- On the Claude route with "Type while speaking" on, each sentence is a connection of its own, and up to a second of audio after a pause is sent twice while Transcribber waits for the sentence end. Whether the service limits many short connections is not known.

## Uninstall

Open Settings, Apps, Installed apps, find Transcribber and choose Uninstall. This also removes its autostart entry and the shortcuts. The uninstaller offers to delete the two data folders as well; if you skip that, they stay.

## Building it yourself

You need Rust with the MSVC toolchain. Node.js is only needed to build the installer.

```powershell
cd src-tauri
cargo test                     # unit tests, including replays of recorded Claude streams
cargo run -- --dry-run         # debug build: runs everything, but never types, never presses Enter, never touches the clipboard and writes, deletes or repairs no recording
cargo build --release          # target\release\transcribber.exe
```

To build the installer, run `npx @tauri-apps/cli@2 build` in the repository root. It ends up in `src-tauri\target\release\bundle\nsis`.

Only one copy of Transcribber runs at a time. Quit the installed copy from its tray menu before you start a build, otherwise the build only opens the settings of the installed copy. A release build also points the autostart entry at itself when it starts; debug builds never touch it.

The live tests call both real services with a recording you provide (16 kHz, mono, 16-bit WAV):

```powershell
$env:TRANSCRIBBER_TEST_WAV = "C:\path\to\sample.wav"
cargo test -- --ignored live_
```

There is no npm step for the app itself. The interface is plain HTML, CSS and JavaScript in `ui/`.

### Making a release

Raise `version` in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` and the placeholder in `.github/ISSUE_TEMPLATE/bug.yml`, run `cargo build` in `src-tauri` so that `Cargo.lock` picks up the new version, commit these four files, and push a tag with the same version:

```powershell
git tag v<version>
git push origin v<version>
```

The [release workflow](.github/workflows/release.yml) checks that the tag matches both version fields, builds the installer on GitHub, writes `SHA256SUMS.txt` (the agent prompt above checks it) and creates a draft release with both files. Check the draft, write what changed and publish it. Started by hand (Actions, Release, Run workflow), the workflow only builds, writes the checksum and keeps both files as a workflow artifact for seven days.

Once the repository is public, the workflow also attests where the installer was built. Anyone can check that with:

```powershell
gh attestation verify Transcribber_<version>_x64-setup.exe --repo maystudios/Transcribber
```

## Project documents

- [APP.md](APP.md): goals, fixed decisions and working rules for the people and AI agents who work on the app (German).
- [DESIGN.md](DESIGN.md): how the app looks and moves, with the reasons.
- [docs/research/](docs/research/): how the two speech endpoints work, and how the Claude stream reworks its text, with measurements.
- [anti-slop/](anti-slop/): the design audit and the checks it passed before delivery.

## Code map

| File | What it does |
| --- | --- |
| `src-tauri/src/main.rs` | tray, windows, commands, registration of both shortcuts |
| `src-tauri/src/session.rs` | one dictation from start to finish: live typing and corrections, Enter, clipboard, the recording, updates for the pill |
| `src-tauri/src/diff.rs` | the Backspaces and text that turn what was typed into what Claude now says |
| `src-tauri/src/audio.rs` | microphone capture, converted to 16 kHz mono, with a copy of each chunk for a kept dictation; the WAV header for the Codex upload and the recordings |
| `src-tauri/src/recordings.rs` | "Keep recordings": writes each dictation's WAV while it runs and its TXT at the end, deletes the oldest beyond the chosen number, repairs WAV files a crash left unfinished, opens the folder |
| `src-tauri/src/providers/claude/` | Claude voice stream client (`socket.rs`); one stream per sentence while typing live: the cut rule (`cut.rs`), the warm spare and the stream lifecycle (`streams.rs`), sentence finals in order and trimmed (`segments.rs`, `sentences.rs`) |
| `src-tauri/src/providers/voice_activity.rs` | speech or silence per 20 ms, used by both routes to find pauses |
| `src-tauri/src/providers/codex.rs` | cuts speech at pauses and sends each section to Codex in order |
| `src-tauri/src/inject.rs` | types text, presses Backspace and Enter through Windows input |
| `src-tauri/src/clipboard.rs` | puts the whole text into the clipboard when "Copy to clipboard" is on |
| `src-tauri/src/overlay.rs` | the pill at the bottom of the screen, which never takes the focus |
| `src-tauri/src/tray.rs` | the tray icon for each state, and keeping it visible next to the clock |
| `src-tauri/src/i18n.rs` | English and German texts (`src-tauri/i18n/`) |
| `src-tauri/src/chrome.rs` | rounded window corners |
| `src-tauri/src/autostart.rs` | the autostart entry in the registry |
| `src-tauri/src/auth.rs` | reads the CLI sign-in tokens |
| `src-tauri/src/settings.rs` | loads, checks and saves the settings |
| `src-tauri/windows/hooks.nsh` | installer hook that removes the autostart entry on uninstall |

## Contributing

Bug reports and ideas are welcome as issues. Before you send a pull request, read [CONTRIBUTING.md](CONTRIBUTING.md). Security problems go through the Security tab instead; see [SECURITY.md](SECURITY.md).

## License

Transcribber is licensed under either of the [Apache License 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.
