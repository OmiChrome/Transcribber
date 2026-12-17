# Try Transcribber on Linux (CachyOS / KDE)

Bare-bones Linux port for testing. Made for CachyOS + KDE Plasma (Wayland).

## Install (one time, nothing to compile)

```bash
curl -fsSL https://raw.githubusercontent.com/OmiChrome/Transcribber/main/linux/setup.sh | bash
```

It asks for your sudo password once, installs a few packages, downloads the ready-made app, and sets **Meta+H** as the dictation key. Run it again any time to update.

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
