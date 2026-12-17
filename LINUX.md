# Try Transcribber on Linux (CachyOS / KDE)

Bare-bones test build. Nothing is installed: the app keeps all its files in `transcribber-data/` next to the binary.

## Run

```bash
mkdir transcribber-test; cd transcribber-test
curl -fLo transcribber https://raw.githubusercontent.com/OmiChrome/Transcribber/main/linux/transcribber; chmod +x transcribber
./transcribber
```

Needs `webkit2gtk-4.1` (pacman). For typing: `ydotool` with `ydotoold` running.

## Use

1. Be logged in to Claude Code (`claude`) or Codex (`codex`).
2. Click **I understand, continue**, pick Claude Code or Codex.
3. Click into a window, then from another terminal run `./transcribber --toggle` to start, speak, run it again to stop. Or bind that command to a key in KDE.
4. `./transcribber --dry-run` tests without typing anything.

## Remove

```bash
cd ..; rm -rf transcribber-test
```

`linux/setup.sh` is the optional full install (app menu, Meta+H, typing permission).
