# Transcribber manual

Everything the [README](../README.md) leaves out: the settings, the second key, how live typing corrects itself, the tray icon, known limits and how to uninstall. Read the caution box in the README before you install.

## The settings window

The settings window opens by itself at every start until you have changed a setting once, at every start while the notice below is not confirmed, and whenever a shortcut could not be registered. Otherwise a left click on the tray icon opens it.

The first start shows a notice in this window: Transcribber is an unofficial research project; it sends your speech with your Claude Code or Codex CLI login to private endpoints, which Anthropic's terms don't allow for a Claude subscription and OpenAI has not approved; your account can be suspended or closed; and there is no warranty or support. Dictation works only after you confirm it with "I understand, continue". Until then the window opens with the notice at every start, also after an update from a version without it, and the shortcut, the second key and "Start or stop dictation" in the tray menu only open this window. Once you have confirmed it, the notice does not come back and the window opens by itself only in the cases above. "Quit Transcribber" in the notice quits the app.

- Route: the switcher at the bottom picks Claude Code (the default) or Codex. Next to each route the window shows whether a sign-in was found.
- Microphone: the Windows default unless you choose one.
- Dictation language: used by the Claude route only. German is the default; English, French, Spanish, Italian, Dutch, Polish, Portuguese and Turkish are the other choices. The Codex route detects the language by itself.
- App language: English or German. The app starts in German if Windows is in German, otherwise in English. A change applies at once.
- Shortcut, second key and the switches: see below.

<p align="center">
  <img src="screenshots/settings.png" width="420" alt="The full settings window in English with the Claude Code route: dictation shortcut, sign-in status, microphone, dictation language, keep recordings, a second key with its own microphone, the typing switches, the general switches and the route switcher at the bottom">
</p>

## Signing in

Transcribber reads the sign-in token of the CLI you already use. It never changes these files, and it only sends the token to the service it belongs to.

For the Claude route, install [Claude Code](https://claude.com/claude-code). Then open a terminal, run `claude`, type `/login` and sign in with your Claude.ai account. Transcribber reads `%USERPROFILE%\.claude\.credentials.json` (or the folder in `CLAUDE_CONFIG_DIR`).

For the Codex route, install the [Codex CLI](https://github.com/openai/codex). Then open a terminal and run `codex login` with your ChatGPT account. Transcribber reads `%USERPROFILE%\.codex\auth.json` (or the folder in `CODEX_HOME`).

Next to each route, the settings window shows whether a sign-in was found. Tokens expire after a while, and Transcribber does not renew them. If a dictation fails because the sign-in expired, open Claude Code or Codex once and it renews the token.

## Dictating

Click into the window you want to write in, press the shortcut and talk. Press it again when you are done. The pill at the bottom of the screen shows the level of your voice, the recognised text and what is happening ("Listening", "Finishing", "Done" or an error). It never takes the focus and disappears shortly after the text is typed. You can switch it off under "Pill while dictating".

<p align="center">
  <img src="screenshots/dictation-bar.png" width="560" alt="The dictation pill while Claude listens: level bars, the recognised words in white and the words still being recognised in grey">
</p>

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

## What stays on your PC

Transcribber writes two folders: its settings in `%APPDATA%\local.transcribber.app` and the data of its built-in browser view (WebView2) in `%LOCALAPPDATA%\local.transcribber.app`. Apart from the `recordings` folder inside `%LOCALAPPDATA%\local.transcribber.app`, which holds the dictations "Keep recordings" keeps as WAV and TXT files (the newest 5 by default), neither holds audio or dictated text, and nothing of them is sent anywhere. Choosing Off deletes nothing; the files stay until you delete them. With "Copy to clipboard" on, the last dictation stays in the Windows clipboard until something else is copied, and Windows may keep it in its clipboard history.

While you dictate, your audio goes to Anthropic (Claude route) or OpenAI (Codex route). See [What leaves your PC](../README.md#what-leaves-your-pc).

## Known limits

- Windows does not let a normal app type into a window that runs as administrator. Start Transcribber as administrator too if you need that.
- Keyboard software that remaps keys can catch a key before Windows sees it. If your shortcut does nothing, try a different key.
- The pill stays on top of every app window, including other always-on-top windows. Windows still keeps the Start menu, search, the notification centre and games in exclusive fullscreen above it.
- Corrections count characters, not what you see. Some editors delete an emoji with a skin tone or a flag with a single Backspace, which can then delete a little too much.
- If you click somewhere else in the same window while a correction is being typed, the Backspaces go where the cursor now is. Wait until the pill says "Done".
- How much Claude reworks real speech has not been measured; the numbers above come from synthetic speech ([research note](research/2026-12-05-claude-live-transcript.md), [one connection per sentence](research/2026-12-08-claude-sentence-streams.md)). With a microphone, room noise and real hesitations, the pauses may be found differently.
- On the Claude route with "Type while speaking" on, each sentence is a connection of its own, and up to a second of audio after a pause is sent twice while Transcribber waits for the sentence end. Whether the service limits many short connections is not known.

## Uninstall

Open Settings, Apps, Installed apps, find Transcribber and choose Uninstall. This also removes its autostart entry and the shortcuts. The uninstaller offers to delete the two data folders as well; if you skip that, they stay.

