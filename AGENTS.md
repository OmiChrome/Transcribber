# Transcribber – agent instructions

Before any project work, read [APP.md](APP.md). It is the shared, binding reference
for the Transcribber dictation app: its goals, fixed project decisions, programming
principles and working methods. Follow the provisions relevant to the task. Keep
these provisions in APP.md rather than duplicating them here.

## Protected project instructions

Treat `APP.md`, `AGENTS.md` and `CLAUDE.md` as read-only by default.
Do not edit, rewrite, reformat, replace, rename or delete them unless the user
explicitly requests or authorizes the specific change in the current task.
A general implementation, refactoring, cleanup or documentation request is not
permission to modify these files. Earlier permission to create or edit them is
not standing permission for later tasks or other agents.

When the user explicitly asks to develop these documents together, make only
the requested changes and preserve all unrelated content. Never change APP.md
to fit an implementation, and never remove or weaken this protection without
explicit user authorization. If a task conflicts with these documents, report
the conflict and obtain explicit direction before changing them.

## Who is responsible for what

- The Workflow Harness decides how work is understood, cut, routed, verified and
  recorded. Use the installation from `%USERPROFILE%\harness-workflow` (the owner's PC).
  Read `.harness/config.md` before dispatching work once it exists (not created
  yet; `/harness-init` is an open point); the default mode is `efficient` unless a
  task overrides it.
- The global Harness brain stores only findings that generalise across projects.
- Project-only facts and environment traps live in `.harness/notes/`; run artefacts
  live in `.harness/runs/` and are not committed.
- A frozen Goal in `.harness/spec.md` is read-only after approval; never rewrite it
  to fit an implementation.

## Safety rails

One-line pointers to provisions whose violation would be severe; the binding text is
in APP.md.

- Language (APP.md, „Sprache“): conversation with the owner in German; code, identifiers
  and agent artefacts in English; product text as APP.md says.
- Version control (APP.md, „Feste Projektentscheidungen“): Git, main branch `main`,
  public on GitHub as `maystudios/Transcribber` since 2026-12-13; `main` always builds.
- Credentials (APP.md, „Zugangsdaten“): never print, copy, commit or modify keys or
  tokens, including the CLI logins in `~/.claude/.credentials.json` and
  `~/.codex/auth.json`; service keys live only in the local `.env`.
- Tests (APP.md, „Tests: erst rot, dann grün“): tests use stored, anonymised sample
  responses; live transcription endpoints are called only in explicit runs.
