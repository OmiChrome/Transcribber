<h1 align="center">Transcribber</h1>

> [!CAUTION]
> **Unofficial research project. Using it can get your Claude or ChatGPT account suspended.**
>
> Transcribber is not made, endorsed or supported by Anthropic or OpenAI. It reads the login token of your Claude Code or Codex CLI and sends it with each request to private, undocumented endpoints that those tools use for their own voice input. Since version 0.5.1 it names itself in those requests (`User-Agent: transcribber/<version>`) instead of posing as Claude Code or the Codex CLI. That makes the requests honest, not allowed.
>
> The Claude Code documentation ([Legal and compliance, "Authentication and credential use"](https://code.claude.com/docs/en/legal-and-compliance)) says: "Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users." It also says that "developers may not collect, store, or intermediate Claude.ai credentials or session tokens" and that "Anthropic reserves the right to take measures to enforce these restrictions and may do so without prior notice." Claude's help centre ([Log in to your Claude account](https://support.claude.com/en/articles/13189465-logging-in-to-your-claude-account)) adds: "Use of third-party tools that misrepresent their identity to Anthropic's servers [...] is prohibited". Up to version 0.5.0, Transcribber did exactly that. OpenAI's help centre ([Using your ChatGPT plan in other apps and sites](https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites)) allows a ChatGPT plan in "participating" apps and says "supported open-source tools remain available to all ChatGPT users"; Transcribber has no approval from OpenAI. Possible results include a suspended or banned account, and either route can stop working at any time.
>
> This repository is an experiment, published as is for research and education: it documents how these voice endpoints behave. There is no support, and the software comes without any warranty (see [License and legal](#license-and-legal)). Whether your provider's terms allow this use is for you to check before you sign in. If you install it, you do so at your own risk and you are responsible for what happens to your accounts. If that is a problem for you, don't install it.

<p align="center">
  <b>Voice typing for the window you are working in, on Windows.</b><br>
  Press a shortcut, talk, press it again. Your words are typed where your cursor is: Claude Code, Codex, a terminal, a browser, an editor.<br>
  Free and open source. No API key: the speech recognition comes from the Claude Code or Codex CLI login you already have.
</p>

<p align="center">
  <a href="https://github.com/maystudios/Transcribber/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/maystudios/Transcribber?style=flat-square&label=release"></a>
  <a href="https://github.com/maystudios/Transcribber/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/maystudios/Transcribber/total?style=flat-square"></a>
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows%2011-0078D4?style=flat-square">
  <img alt="Rust and Tauri 2" src="https://img.shields.io/badge/Rust%20%2B%20Tauri%202-b7410e?style=flat-square">
  <a href="#license-and-legal"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-555?style=flat-square"></a>
  <a href="https://github.com/maystudios/Transcribber/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/maystudios/Transcribber?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/maystudios/Transcribber/releases/latest"><b>Download</b></a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="docs/usage.md">Manual</a> ·
  <a href="#faq">FAQ</a>
</p>

<p align="center">
  <img src="docs/demo.webp" width="880" alt="Staged product film of Transcribber for Windows 11. It opens with: Free voice typing for Windows 11, free and open source, no API key, runs on your Claude Code or Codex subscription. Then it says: press any key you like, talk, press it again, with the example keys F9, Pause and Ctrl+Shift+Space; Ctrl+Shift+Space turn into the dictation pill, the words appear in a terminal while the pill shows voice bars and live text, Transcribber fixes a changed word with Backspace, presses Enter and shows Done. Then the pill grows into the end card.">
</p>

## Why

If you would rather talk to Claude Code than type to it, you hit a limit quickly: Claude Code and the Codex CLI both have voice input, but it only works inside them. Transcribber takes that same speech recognition and sends the text to whatever window you are working in, including the terminal those CLIs run in.

It types the way a keyboard does. The window keeps its focus, nothing is pasted, and your clipboard stays untouched unless you turn on "Copy to clipboard".

## What it does

- On the Claude route, words appear while you are still talking. They are typed word by word (in tests with synthetic speech, a median of 0.7 seconds after they were spoken). About a second after you finish a sentence, Claude sends its final version and Transcribber fixes whatever changed with Backspace.
- On the Codex route, your speech is cut at pauses and each piece is typed once Codex has recognised it. Nothing is rewritten afterwards.
- One shortcut starts and stops a dictation (Ctrl+Shift+Space by default). A second key can listen on another microphone, for example a headset.
- It can press Enter at the end, so a dictated prompt goes out without touching the keyboard.
- It can also copy the whole dictation to the clipboard when you are done.
- By default it keeps your 5 newest dictations as WAV and TXT files on your PC (choose Off, 1, 5, 10 or 20). When a route fails halfway through a long dictation, the audio is still there.
- A small pill at the bottom of the screen shows your voice level and the live text. It never takes the focus.
- The interface is in English or German. On the Claude route you choose the dictation language (German by default; also English, French, Spanish, Italian, Dutch, Polish, Portuguese or Turkish). Codex detects the language by itself.
- It is small: Rust and Tauri 2, plain HTML, CSS and JavaScript, no Electron, an installer of about 2 MB. It installs for your Windows user without admin rights.

<p align="center">
  <img src="docs/screenshots/hero.png" width="880" alt="Transcribber's settings window twice, side by side: on the left with the Claude Code route in orange, on the right with the Codex route in green. Below them the dictation pill at the bottom of the screen, showing live text while you speak.">
</p>

## Quick start

You need 64-bit Windows 11, a microphone and an internet connection.

1. Sign in to at least one of the two CLIs.
   - [Claude Code](https://claude.com/claude-code): open a terminal, run `claude`, type `/login` and sign in with your Claude.ai account.
   - [Codex CLI](https://github.com/openai/codex): run `codex login` and sign in with your ChatGPT account.
2. Download `Transcribber_<version>_x64-setup.exe` from the [latest release](https://github.com/maystudios/Transcribber/releases/latest) and run it. The installer isn't code-signed, so SmartScreen may stop it: click "More info", then "Run anyway".
   With [Scoop](https://scoop.sh) instead: run `scoop bucket add maystudios https://github.com/maystudios/scoop-bucket` and `scoop install maystudios/transcribber`, then start Transcribber from the Start menu.
3. Transcribber starts in the tray next to the clock and opens its settings. Pick the route at the bottom of the window and, for the Claude route, the dictation language (German by default).
4. Click into any text field, press Ctrl+Shift+Space, talk, and press it again.

To update, run the installer of a newer release. Your settings stay. The [manual](docs/usage.md) explains the settings, the second key, the tray icon, the known limits and how to uninstall.

<details>
<summary>Let an AI agent install it for you</summary>

Paste this into Claude Code, Codex or any other agent that can run commands on your PC:

```text
Install the Windows app Transcribber from https://github.com/maystudios/Transcribber on this PC. Use PowerShell. Go step by step; if a step fails, stop and tell me what went wrong.

1. Check that this PC runs 64-bit Windows 11.
2. Download the setup exe and SHA256SUMS.txt of the latest release into a new, empty folder:
   $dir = Join-Path $env:TEMP ("transcribber-setup-" + (Get-Date -Format yyyyMMddHHmmss))
   New-Item -ItemType Directory -Path $dir | Out-Null
   $release = Invoke-RestMethod https://api.github.com/repos/maystudios/Transcribber/releases/latest
   $release.assets | Where-Object { $_.name -like "*-setup.exe" -or $_.name -eq "SHA256SUMS.txt" } | ForEach-Object { Invoke-WebRequest $_.browser_download_url -OutFile (Join-Path $dir $_.name) }
3. Compare the SHA-256 of the setup exe (Get-FileHash) with its line in SHA256SUMS.txt. Stop if they differ.
4. Install silently for the current user, wait until it is done and check the exit code (0 means success):
   $p = Start-Process -FilePath "<path of the setup exe>" -ArgumentList "/S" -Wait -PassThru; $p.ExitCode
5. Check only whether the sign-in files exist. Do not open, print, copy or change them, they contain tokens:
   Claude route: Join-Path $env:USERPROFILE ".claude\.credentials.json"  (or ".credentials.json" in $env:CLAUDE_CONFIG_DIR if that is set)
   Codex route:  Join-Path $env:USERPROFILE ".codex\auth.json"  (or "auth.json" in $env:CODEX_HOME if that is set)
   If neither exists, tell me to sign in to one of them: in a terminal run "claude" and then "/login", or run "codex login". Do not sign in for me.
6. Start "$env:LOCALAPPDATA\Transcribber\transcribber.exe". It goes to the tray and opens its settings window.
7. Do not test it by pressing keys, typing or clicking in other windows. Instead tell me: choose the route and microphone in the settings window, then press Ctrl+Shift+Space in any window, speak, and press Ctrl+Shift+Space again.
```

</details>

## How it works

Transcribber has no speech recognition of its own. It records your microphone, converts the audio to 16 kHz mono and hands it to one of two routes:

| | Claude Code route | Codex route |
| --- | --- | --- |
| Endpoint | WebSocket `wss://api.anthropic.com/api/ws/speech_to_text/voice_stream` | `POST https://chatgpt.com/backend-api/transcribe` |
| Login it reads | `%USERPROFILE%\.claude\.credentials.json` (or `CLAUDE_CONFIG_DIR`) | `%USERPROFILE%\.codex\auth.json` (or `CODEX_HOME`) |
| What you see | Words while you speak, then each sentence corrected about a second after it ends | Each section once it is recognised, cut at about 0.7 seconds of silence and every 25 seconds at the latest |
| Dictation language | You choose | Detected |

With live typing on, the Claude route opens one stream per sentence. When you pause after a sentence, Transcribber waits up to a second for Claude to close it with a full stop, then asks for the final version of that sentence while you keep talking. Only the last sentence is ever corrected, and only text that this dictation typed itself. If you prefer no Backspace at all, switch "Type" to "Sentence by sentence" and each sentence is typed once, when it is finished.

Text goes in through Windows `SendInput` with `KEYEVENTF_UNICODE`, after Ctrl, Alt, Shift and Win have been released. That is why it works in terminals and never touches the clipboard. Text only goes to the window you started in: if you switch away, typing pauses until you come back.

Transcribber never changes the login files and does not renew tokens. When one expires, open Claude Code or Codex once and it is renewed.

The [research notes](docs/research/) have the details: message formats, timings, and how often Claude rewrites its first guess.

## What leaves your PC

Your audio goes to Anthropic (Claude route) or OpenAI (Codex route) and nowhere else. On the Codex route, OpenAI's reply says it keeps the uploaded audio for 30 days. The login token is only ever sent to the service it belongs to. There is no telemetry; the app talks to those two endpoints and nothing else.

On your PC, the settings live in `%APPDATA%\local.transcribber.app`. With "Keep recordings" set to anything but Off (5 by default), the newest dictations stay as WAV and TXT files in `%LOCALAPPDATA%\local.transcribber.app\recordings`. Set it to Off if you don't want that; existing files then stay until you delete them.

## FAQ

**Is this an official Anthropic or OpenAI tool?**
No. Neither company is involved, and neither has approved it.

**Can my account get banned?**
Yes, that can happen. Read the caution box at the top. Anthropic's policy forbids third-party apps from using Claude.ai logins, and it says it may enforce that without notice.

**Do I need an API key?**
No. Transcribber reads the token of the CLI you are signed in to and sends it with each request. That is also why your account is at risk.

**Does it work offline or with a local Whisper model?**
No. Both routes need the internet, and there is no local model.

**Does it run on macOS or Linux?**
No. It types through the Windows API SendInput and relies on the rounded window corners of Windows 11.

**Which apps can it type into?**
Any window that takes keyboard input. One known exception is a window running as administrator: Windows only lets Transcribber type there if Transcribber runs as administrator too. The [manual](docs/usage.md#known-limits) lists the other limits.

**Why does it type instead of pasting?**
Pasting would overwrite your clipboard. Typing leaves the clipboard alone, and the target window never loses its focus.

## Build it yourself

You need Rust with the MSVC toolchain. Node.js is only needed for the installer.

```powershell
cd src-tauri
cargo test                     # unit tests, including replays of recorded Claude streams
cargo run -- --dry-run         # runs everything, but never types, never presses Enter, never touches the clipboard and writes, deletes or repairs no recording
cargo build --release          # target\release\transcribber.exe
```

`npx @tauri-apps/cli@2 build` in the repository root builds the installer into `src-tauri\target\release\bundle\nsis`. Only one copy of Transcribber runs at a time: quit the installed one from its tray menu before you start a build, otherwise the build only opens the settings of the installed copy. A release build also points the autostart entry at itself when it starts; debug builds never touch it. [CONTRIBUTING.md](CONTRIBUTING.md) has the checks a pull request has to pass, the live tests and how releases are made.

## How this repository was built

Most of the code was written by AI coding agents, mainly Claude Code; a co-developer added features through pull requests. The rules the agents work under are in [APP.md](APP.md) (the internal working spec, in German) and [AGENTS.md](AGENTS.md). APP.md was written before the decision to publish, so parts of it may be out of date. [DESIGN.md](DESIGN.md) explains the look and the reasons behind it, [docs/research/](docs/research/) holds the measurements, and [anti-slop/](anti-slop/) the design audit the interface went through.

## Contributing

Bug reports and ideas are welcome as issues. Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request. Security problems go through the Security tab instead; see [SECURITY.md](SECURITY.md).

## License and legal

Transcribber is licensed under the [Apache License 2.0](LICENSE). Releases up to 0.5.0 were published under MIT or Apache-2.0, and they keep that licence.

The software comes "as is", without warranty of any kind. As far as the law allows, the authors are not liable for damage caused by using it, including suspended or closed accounts, lost subscriptions, lost or wrong dictations and text typed into the wrong window. Sections 7 and 8 of the licence have the exact terms.

Whether you use Transcribber, and with which account, is your decision. The authors don't promise that any provider allows it, and they don't ask anyone to break a provider's terms.

Claude and Claude Code are trademarks of Anthropic. ChatGPT, Codex and OpenAI are trademarks of OpenAI. The app names both routes in text and shows no logo of either company. This project is not affiliated with either company.

If you speak for Anthropic or OpenAI and want something in this repository changed or taken down, open an issue. Such requests are handled quickly, up to taking the repository down.

## Star history

<a href="https://star-history.com/#maystudios/Transcribber&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=maystudios/Transcribber&type=Date&theme=dark">
    <img alt="Star history of maystudios/Transcribber" src="https://api.star-history.com/svg?repos=maystudios/Transcribber&type=Date">
  </picture>
</a>
