# Security policy

## Supported versions

Only the latest release gets security fixes. To update, run the installer of the latest release.

## Reporting a problem

Please do not open a public issue for a security problem. Use "Report a vulnerability" on this repository's [Security tab](https://github.com/maystudios/Transcribber/security/advisories/new). The report stays private between you and the maintainer until a fix is released.

Say which version you used, what an attacker could do and how to reproduce it. Never include real tokens, the contents of `.credentials.json` or `auth.json`, or recordings of other people.

## What counts

Transcribber reads the sign-in tokens of Claude Code and the Codex CLI, sends audio to Anthropic or OpenAI, and types into other windows. These are security problems, for example:

- a token is written to disk, logged, or sent anywhere other than the service it belongs to
- text is typed into a window the dictation does not belong to: the window that was active when you pressed the hotkey or, for a dictation started from the tray menu, the first window you switch to
- another program or a web page can start a dictation or make Transcribber type
- the installer or the autostart entry can be used to run other code
