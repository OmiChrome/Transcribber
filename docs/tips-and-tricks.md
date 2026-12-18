# Tips and tricks from porting Transcribber to Linux

Lessons that carry over to any app, not just dictation tools. Each one cost real time once.

## Planning

- **Find the platform code first.** One `grep -rn "windows\|cfg("` showed every Windows-only module in a minute. Do this before writing anything.
- **Aim for "works on my machine" first.** One distro, one desktop. Making it work everywhere comes later, if ever.

## Code structure

- **Swap whole files, don't sprinkle `if` checks.** Keep the original file and add a `_linux` twin, then pick one at compile time:
  ```rust
  #[cfg(windows)] mod overlay;
  #[cfg(not(windows))] #[path = "overlay_linux.rs"] mod overlay;
  ```
  Same function names in both, so the rest of the app doesn't notice.
- **Put hardware behind a trait.** The keyboard was a `Keyboard` trait, so tests used a fake keyboard and never typed for real. That one decision made the port safe.
- **Copy the shape, not the behaviour.** The Linux version builds the same "key press" structs as Windows, then turns them into commands. All the existing typing logic and its tests kept working unchanged.
- **Shell out to small tools when an API is missing.** Wayland has no typing API, so the app runs `ydotool`, then falls back to `wtype`, then `xdotool`. Same for the clipboard (`wl-copy`, then `xclip`).
- **Use a CLI flag when the desktop blocks something.** Wayland apps can't grab global hotkeys. A `--toggle` flag plus a single-instance plugin lets a desktop shortcut control the running app.

## Linux desktop traps

- **Wayland hides a lot.** You can't read which window has focus, place windows, or keep them on top. Running under XWayland (`GDK_BACKEND=x11`) gets most of it back.
- **Blank WebView windows:** set `WEBKIT_DISABLE_DMABUF_RENDERER=1`.
- **GTK crashes if you change a window before it was ever shown** (for example, click-through on a hidden window). Do it after `show()`.
- **Windows paths don't exist:** `USERPROFILE` → `HOME`, `explorer.exe` → `xdg-open`, the Registry → a file.
- **Tauri on Linux wants `icons/icon.png`,** not just `.ico`.

## Testing without the real machine

- **Run GUI apps headless:** `Xvfb :99 &` then `DISPLAY=:99 ./app`, and grab a screenshot to check the window really draws.
- **Single-instance needs D-Bus.** Start one `dbus-daemon --session` and share it, or a second launch won't find the first.
- **Test real typing in a throwaway terminal:** open `xterm` under Xvfb, type into it, read back what landed. Mark such tests `#[ignore]` so CI never runs them.
- **Check the other platform without owning it:** `rustup target add x86_64-pc-windows-msvc` then `cargo clippy --target x86_64-pc-windows-msvc`. This caught a Windows-only compile error before CI did.
- **Run what CI runs before pushing:** `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`.

## Shipping to someone else

- **Never make the tester compile.** Ship a prebuilt binary. Users notice a 10-minute build.
- **Build on an older system for compatibility.** A binary built against an older glibc runs on newer distros (Ubuntu 24.04 build → CachyOS works).
- **Check what the binary needs:** `readelf -d app | grep NEEDED`. Only list system libraries the target distro ships.
- **Make it portable.** Point `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_STATE_HOME` at a folder next to the binary at startup. Then deleting the folder removes every trace.
- **Give a 3-line command, not an installer.** Download, `chmod +x`, run.
- **Verify the download, not just the build.** Fetch the file from the public URL and `cmp` it with what you built.

## Measuring

- **Count every process.** WebView apps spawn helpers. Add up `Pss` from `/proc/<pid>/smaps_rollup` for the app and its children (`pgrep -P`), not just the main process.
- **Close windows you don't need.** Each WebView window is its own ~50–75 MB process. Create it on open, destroy it on close.
