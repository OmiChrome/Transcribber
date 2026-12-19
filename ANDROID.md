# Transcribber on Android

A voice keyboard: tap the mic in any app, speak, tap again. Claude Code shows the text live as you speak; Codex types it when you stop.

## Install

1. On your phone, download [Transcribber.apk](https://github.com/OmiChrome/Transcribber/raw/main/android/Transcribber.apk) and open it. Allow "install unknown apps" if asked.
2. Open **Transcribber** and do the 4 steps on screen: allow the microphone, turn on the keyboard, paste your login, then pick Claude Code or Codex.

## Getting your login onto the phone

On your PC, copy the login file to the clipboard:

```bash
wl-copy < ~/.claude/.credentials.json
```

or, for Codex:

```bash
wl-copy < ~/.codex/auth.json
```

Then send the clipboard to your phone (KDE Connect does this), and tap **Paste login from clipboard** in the app.

A Claude login expires after a few hours. When it does, run `claude` on your PC once, then paste it again.

## Use

Tap a text field, switch to the Transcribber keyboard (⌨ switches back), tap the orange button, speak, tap again.

Requires Android 9 or newer. Built in `android/` with `./gradlew assembleRelease`.
