# Transcribber on Android

A voice keyboard: tap the mic in any app, speak, tap again. Claude Code shows the text live as you speak; Codex types it when you stop.

## Install

1. On your phone, download [Transcribber.apk](https://github.com/OmiChrome/Transcribber/raw/main/android/Transcribber.apk) and open it. Allow "install unknown apps" if asked.
2. Open **Transcribber** and do the steps on screen: allow the microphone, turn on the keyboard, sign in, then pick Claude Code or Codex.

## Sign in (on the phone, no PC needed)

- **Claude:** tap **Sign in to Claude**, sign in in the browser, copy the code it shows, come back and tap **Finish Claude sign-in**.
- **Codex:** tap **Sign in to Codex**. The app copies a short code and opens OpenAI's page; paste the code there, approve, and come back. If OpenAI says device sign-in is off, turn on device code sign-in for Codex in your ChatGPT security settings.

Logins renew themselves, so you sign in once. Pasting a login file from a PC (`~/.claude/.credentials.json` or `~/.codex/auth.json`) still works too.

## Use

Tap a text field, switch to the Transcribber keyboard (⌨ switches back), tap the orange button, speak, tap again.

Requires Android 9 or newer. Built in `android/` with `./gradlew assembleRelease`.
