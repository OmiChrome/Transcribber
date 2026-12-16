# Try Transcribber on Linux (CachyOS / KDE)

Bare-bones Linux port for testing. Made for CachyOS + KDE Plasma (Wayland).

## Install (one time)

```bash
git clone -b claude/cool-ritchie-bve9m3 https://github.com/OmiChrome/Transcribber.git
```

```bash
cd Transcribber && ./linux/setup.sh
```

The script asks for your sudo password once. It installs packages, builds the app (a few minutes), and sets **Meta+H** as the dictation key.

## Use

1. You need to be logged in to **Claude Code** (`claude`) or **Codex** (`codex`) on this machine. Transcribber uses that login.
2. Start it: open **Transcribber** from the app menu (or run `~/.local/bin/transcribber`).
3. Click **I understand, continue**, then pick Claude Code or Codex at the bottom.
4. Click into any window (e.g. a terminal), press **Meta+H**, speak, press **Meta+H** again. The text gets typed.

## If something's off

- **Meta+H does nothing:** System Settings → Keyboard → Shortcuts → search "Transcribber" → set a key. Or log out and back in once.
- **Nothing gets typed:** log out and back in once (typing permission), then try again.
- **Test without typing anything:** `~/.local/bin/transcribber --dry-run`
- **See errors:** quit it from the tray, then run `~/.local/bin/transcribber` in a terminal.

## Linux limits

- Only plain English letters type reliably (ydotool limit).
- The pill can't tell which window you're in. Don't switch windows while it types.
