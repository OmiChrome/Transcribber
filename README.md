# Transcribber

Transcribber is a small Windows tray app for dictation. You press a hotkey, talk, and press it again. What you said is typed into the window you started in, whether that is a terminal, a browser, an editor or a chat box. It types the text like a keyboard would, so your window keeps the focus and your clipboard stays untouched, unless you turn on "Copy to clipboard" (see [Using it](#using-it)).

<p align="center">
  <img src="docs/screenshots/dictation-bar.png" width="640" alt="The dictation pill at the bottom of the screen while Claude listens: level bars, recognised words in bold, words still being recognised in grey">
</p>

Transcribber has no speech recognition of its own. It sends your voice to one of two services you are probably signed in to already:

| Route | How the text arrives | Sign-in it borrows |
| --- | --- | --- |
| Claude | Words appear live in a small bar at the bottom of the screen. Each finished sentence is typed. | Claude Code, signed in with a Claude.ai account |
| Codex | The bar shows that it is listening. Each sentence is typed after a short pause in your speech. | Codex CLI, signed in with ChatGPT |

The app's interface is in German. For the Claude route you choose the dictation language in the settings: German (the default), English, French, Spanish, Italian, Dutch, Polish, Portuguese or Turkish. The Codex route detects the language by itself.

## Install

You need Windows 11 (64-bit), a microphone, and Claude Code or the Codex CLI installed and signed in (see [Sign-in](#sign-in)).

1. Download `Transcribber_<version>_x64-setup.exe` from the [latest release](../../releases/latest). While the repository is private, you need to be given access first.
2. Run it. It installs into `%LOCALAPPDATA%\Transcribber` for your Windows user only, adds a Start menu and a desktop shortcut, and does not ask for admin rights. The installer is not code-signed yet, so SmartScreen may stop it: click "More info", then "Run anyway".
3. Transcribber starts in the tray, the icons next to the clock. If you don't see it there, click the small "^" arrow. The settings window opens by itself at each start until you have changed a setting once.

In the settings window you pick the route, the microphone and the hotkey. The default hotkey is Ctrl+Shift+Space (on a German keyboard: Strg+Umschalt+Leertaste).

<p align="center">
  <img src="docs/screenshots/settings.png" width="420" alt="The settings window in the Claude Code colour: hotkey, sign-in status, microphone, languages, switches, and the route switcher (Claude Code or Codex) at the bottom">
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

Click into the window you want to write in, press the hotkey and talk. Press the hotkey again when you are done. The bar at the bottom of the screen shows what is happening and disappears shortly after the last sentence is typed.

The hotkey can be a combination or a single key such as F9, Pause or Numpad 0. A single key stops doing its normal job everywhere while Transcribber runs, so pick one you never type with.

Text only goes into the window that was active when you pressed the hotkey. If you switch to another window, typing pauses and catches up once you are back. After you stop, Transcribber waits up to 10 seconds for you to return to that window (pressing the hotkey ends the wait). If some text could not be typed, the bar shows the end of it for a few seconds.

Four switches in the settings window change what happens with the text:

| Switch (German label) | What it does |
| --- | --- |
| "Beim Sprechen tippen" (type while speaking) | On by default: each sentence is typed as soon as it is recognised. Off: everything is typed when you stop. |
| "Zum Schluss Enter drücken" (press Enter when done) | Presses Enter after the last sentence, which sends a chat message or runs a terminal command. Off by default. |
| "In die Zwischenablage kopieren" (copy to clipboard) | Off by default. On: when a dictation ends, after the typing and the Enter, the whole recognised text is also put into the clipboard once, including text that could not be typed. The text is still typed, never pasted. Windows may keep the copied text in its clipboard history (Win+V). If another app holds the clipboard, the bar says the text was not copied. |
| "Mit Windows starten" (start with Windows) | Starts Transcribber when you sign in to Windows. On by default. |

A left click on the tray icon opens the settings. The right-click menu can also start and stop a recording and quit the app. Starting Transcribber a second time opens the settings of the copy that is already running.

## What leaves your PC

While you dictate, your audio goes to Anthropic (Claude route) or OpenAI (Codex route), and nowhere else. On the Codex route, OpenAI's reply says that it keeps the uploaded audio for 30 days. Transcribber itself keeps no recordings and no transcripts.

On your PC it writes two folders: its settings in `%APPDATA%\local.transcribber.app` and the data of its built-in browser view (WebView2) in `%LOCALAPPDATA%\local.transcribber.app`. Neither holds audio or dictated text. With "Copy to clipboard" on, the last dictation stays in the Windows clipboard until something else is copied, and Windows may keep it in its clipboard history.

Both routes use the endpoints that Claude Code and the Codex CLI use internally for their own voice input. They are not public APIs and are not documented, so a change on either side can break a route until Transcribber is updated. Whether the terms of Anthropic and OpenAI allow this use has not been checked. The [research notes](docs/research/2026-12-03-transcription-endpoints.md) describe how the endpoints work.

## Known limits

- Windows does not let a normal app type into a window that runs as administrator. Start Transcribber as administrator too if you need that.
- Keyboard software that remaps keys can catch a key before Windows sees it. If your hotkey does nothing, try a different key.

## Uninstall

Open Settings, Apps, Installed apps, find Transcribber and choose Uninstall. This also removes its autostart entry and the shortcuts. The uninstaller offers to delete the two data folders as well; if you skip that, they stay.

## Building it yourself

You need Rust with the MSVC toolchain. Node.js is only needed to build the installer.

```powershell
cd src-tauri
cargo test                     # unit tests
cargo run -- --dry-run         # debug build: runs everything, but never types, never presses Enter and never touches the clipboard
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

Raise `version` in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, run `cargo build` in `src-tauri` so that `Cargo.lock` picks up the new version, commit all three files, and push a tag with the same version:

```powershell
git tag v<version>
git push origin v<version>
```

The [release workflow](.github/workflows/release.yml) then builds the installer on GitHub, writes `SHA256SUMS.txt` (the agent prompt above checks it) and creates a draft release with both files. Check the draft, write what changed and publish it. Started by hand (Actions, Release, Run workflow), the workflow only builds and keeps the files as a workflow artifact.

Once the repository is public, the workflow also attests where the installer was built. Anyone can check that with:

```powershell
gh attestation verify Transcribber_<version>_x64-setup.exe --repo maystudios/Transcribber
```

## Project documents

- [APP.md](APP.md): goals, fixed decisions and working rules for the people and AI agents who work on the app (German).
- [DESIGN.md](DESIGN.md): how the app looks and moves, with the reasons.
- [anti-slop/](anti-slop/): the design audit and the checks it passed before delivery.

## Code map

| File | What it does |
| --- | --- |
| `src-tauri/src/main.rs` | tray, windows, commands, hotkey registration |
| `src-tauri/src/session.rs` | one dictation from start to finish: typing, Enter, updates for the bar |
| `src-tauri/src/audio.rs` | microphone capture, converted to 16 kHz mono |
| `src-tauri/src/providers/claude.rs` | Claude voice stream client |
| `src-tauri/src/providers/codex.rs` | cuts speech at pauses and sends each sentence to Codex in order |
| `src-tauri/src/inject.rs` | types text and presses Enter through Windows input |
| `src-tauri/src/clipboard.rs` | puts the whole text into the clipboard when "Copy to clipboard" is on |
| `src-tauri/src/overlay.rs` | the bar at the bottom of the screen, which never takes the focus |
| `src-tauri/src/chrome.rs` | rounded window corners |
| `src-tauri/src/autostart.rs` | the autostart entry in the registry |
| `src-tauri/src/auth.rs` | reads the CLI sign-in tokens |
| `src-tauri/src/settings.rs` | loads, checks and saves the settings |
| `src-tauri/windows/hooks.nsh` | installer hook that removes the autostart entry on uninstall |

## Contributing

Bug reports and ideas are welcome as issues. Before you send a pull request, read [CONTRIBUTING.md](CONTRIBUTING.md). Security problems go through the Security tab instead; see [SECURITY.md](SECURITY.md).

## License

Transcribber is licensed under either of the [Apache License 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.
