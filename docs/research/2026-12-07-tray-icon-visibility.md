# Tray icon visibility (NotifyIconSettings)

Checked on 2026-12-07 on a test PC with Windows 11 Pro, build 10.0.26300. Evidence (screenshots, logs) in `.harness/runs/2026-12-07-tray-state/` (not committed).
Microsoft does not document this registry key; everything below is measured, not taken from a
Microsoft source. Forum posts found the same day (Microsoft Tech Community) describe the same
value but are anecdotal and were not used as evidence.

## Layout (read)

`HKEY_CURRENT_USER\Control Panel\NotifyIconSettings` has one subkey per tray icon, named by a
number. Values seen in the subkey of the installed Transcribber:

| Value | Type | Example |
| --- | --- | --- |
| `ExecutablePath` | REG_SZ | `C:\Users\<user>\AppData\Local\Transcribber\transcribber.exe` |
| `UID` | REG_DWORD | 2 |
| `InitialTooltip` | REG_SZ | Transcribber |
| `IconSnapshot` | REG_BINARY | a 32 x 32 PNG |
| `IsPromoted` | REG_DWORD | absent, 0 or 1 |

Programs under Program Files appear with a known-folder GUID instead of the folder, e.g.
`{6D809377-6AF0-444B-8957-A3773F02200E}\Vendor\app.exe`. Paths under the user's
profile (where the per-user installer puts Transcribber, and `src-tauri\target`) appear in full.

Before the test only the entries of two other apps had `IsPromoted` 1; all others,
including the installed Transcribber, had no `IsPromoted` value, and those icons sat behind the
„^“ arrow.

## Measurements

1. **Promoting an existing entry takes effect at once.** `IsPromoted` = 1 written with `reg add`
   into the installed Transcribber's entry: within 2.5 s the icon moved from behind the arrow to
   the visible area, without restarting Explorer (screenshots before and after).
2. **The Windows switch writes 0 and 1.** Settings › Personalisierung › Taskleiste › Andere
   Taskleistensymbole, switch „Transcribber“, toggled through UI Automation: off wrote
   `IsPromoted` = 0 (the value stays, it is not deleted), on wrote 1. So a missing value means
   „never decided“, and 0 is the user's choice to hide the icon.
3. **A new executable gets its entry right after its icon appears.** The release build in
   `src-tauri\target\release` had no entry before its first start. Started with `--dry-run`, its
   entry existed with `IsPromoted` = 1 (written by the app) 662 ms after the start, measured by
   polling every 250 ms; the icon showed in the visible area.
4. **An existing entry without the value is promoted too** (the case after an update). With
   `IsPromoted` deleted from the installed Transcribber's entry, the final build wrote 1 again
   577 ms after its start; the icon showed in the visible area.

## What the app does

At every start with the switch „Symbol in der Taskleiste“ on (added 2026-12-08), and whenever it is
switched on, `tray::keep_visible` reads the entries every 500 ms for 10 s. With the switch off the
app hides the icon itself (`NIS_HIDDEN`) and writes nothing to the registry. Into each existing
entry whose `ExecutablePath` is the running executable (compared without case) and that has no
`IsPromoted` value, it writes 1. An entry with 0 stays hidden; a missing entry is never created.

## Not checked

- Executables under Program Files: their path is stored with a known-folder GUID and is not
  matched, so the app does not promote them. The installer installs per user, so this does not
  occur with it.
- Dragging the icon by hand between the arrow's overflow and the visible area: not measured, so
  it is open whether that writes 0 or removes the value. If it removed the value, the app would
  show the icon again at its next start.
- Whether a future Windows build changes the key or its meaning.
