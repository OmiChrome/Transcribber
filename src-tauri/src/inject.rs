//! Types text into the window that has the keyboard focus (SendInput with KEYEVENTF_UNICODE),
//! checking before every batch that it is still the intended window. The clipboard is never touched.

use std::mem::size_of;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN,
    VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
};

/// Identifies a top-level window (its HWND as a number, so it can cross threads).
pub type WindowId = isize;

/// The window that currently receives keyboard input.
pub fn foreground_window() -> WindowId {
    // SAFETY: GetForegroundWindow has no preconditions.
    unsafe { GetForegroundWindow() as WindowId }
}

/// Shell surfaces that take the focus but never take dictated text.
const SHELL_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    // Transient shell surfaces: Alt+Tab switcher (Windows 10 and 11) and the tray overflow flyout.
    "MultitaskingViewFrame",
    "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "NotifyIconOverflowWindow",
];

/// True for a window that dictated text may go into: not one of ours (settings window, the
/// hidden tray window that owns the open tray menu) and not the taskbar or desktop.
pub fn is_typing_target(window: WindowId) -> bool {
    if window == 0 {
        return false;
    }
    let hwnd = window as HWND;
    let mut process = 0u32;
    // SAFETY: hwnd is only queried; a stale handle makes the calls fail, not misbehave. The class
    // buffer is live and its length is passed.
    let class = unsafe {
        GetWindowThreadProcessId(hwnd, &mut process);
        let mut buffer = [0u16; 64];
        let len = GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..usize::try_from(len).unwrap_or(0)])
    };
    process != std::process::id() && !SHELL_CLASSES.contains(&class.as_str())
}

/// Characters per SendInput call; small batches keep slow targets (terminals) from dropping input.
const CHARS_PER_BATCH: usize = 32;

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Key down and key up for each UTF-16 unit; control characters (line breaks, tabs) become spaces.
fn push_char(ch: char, out: &mut Vec<INPUT>) {
    let ch = if ch.is_control() { ' ' } else { ch };
    let mut units = [0u16; 2];
    for &unit in ch.encode_utf16(&mut units).iter() {
        out.push(key(0, unit, KEYEVENTF_UNICODE));
        out.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
}

pub const BLOCKED: &str =
    "Windows hat die Eingabe blockiert. Läuft das Zielfenster als Administrator?";

/// Why typing stopped before the end.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// Windows rejected the input (UIPI: the target runs elevated) after `typed` bytes.
    Blocked { typed: usize },
    /// Another window came to the front; the first `typed` bytes of the text were typed.
    TargetLost { typed: usize },
}

/// True when Windows accepted every event (UIPI rejects input to elevated windows).
fn send(inputs: &[INPUT]) -> bool {
    if inputs.is_empty() {
        return true;
    }
    // SAFETY: the pointer and length describe a live slice of fully initialised INPUT values.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    sent as usize == inputs.len()
}

/// The text in slices of at most `CHARS_PER_BATCH` characters, each with its byte offset.
fn batches(text: &str) -> Vec<(usize, &str)> {
    let starts: Vec<usize> = text
        .char_indices()
        .map(|(index, _)| index)
        .step_by(CHARS_PER_BATCH)
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(n, &start)| {
            let end = starts.get(n + 1).copied().unwrap_or(text.len());
            (start, &text[start..end])
        })
        .collect()
}

/// Types `text`; `target_active` is checked before every batch, so a window that comes to the
/// front in the middle of a long text gets nothing.
pub fn type_text(text: &str, target_active: impl Fn() -> bool) -> Result<(), Stop> {
    let mut batch = Vec::with_capacity(CHARS_PER_BATCH * 4);
    for (start, part) in batches(text) {
        if !target_active() {
            return Err(Stop::TargetLost { typed: start });
        }
        batch.clear();
        for ch in part.chars() {
            push_char(ch, &mut batch);
        }
        if !send(&batch) {
            return Err(Stop::Blocked { typed: start });
        }
        sleep(Duration::from_millis(2));
    }
    Ok(())
}

pub fn press_enter(target_active: impl Fn() -> bool) -> Result<(), Stop> {
    if !target_active() {
        return Err(Stop::TargetLost { typed: 0 });
    }
    if send(&[key(VK_RETURN, 0, 0), key(VK_RETURN, 0, KEYEVENTF_KEYUP)]) {
        Ok(())
    } else {
        Err(Stop::Blocked { typed: 0 })
    }
}

/// Waits until Ctrl, Alt, Shift and Win are released, so typed characters are not read as shortcuts
/// (the toggle hotkey is usually still held when the recording stops).
pub fn wait_for_modifiers_released(timeout: Duration) {
    let started = Instant::now();
    let modifiers = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN];
    while started.elapsed() < timeout {
        // SAFETY: GetAsyncKeyState only reads the key state for a valid virtual-key code.
        let held = modifiers
            .iter()
            .any(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000 != 0);
        if !held {
            return;
        }
        sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_down_and_up_per_utf16_unit() {
        let mut out = Vec::new();
        push_char('ä', &mut out);
        assert_eq!(out.len(), 2);
        push_char('😀', &mut out); // surrogate pair
        assert_eq!(out.len(), 6);
    }

    #[test]
    fn control_characters_become_spaces() {
        let mut out = Vec::new();
        push_char('\n', &mut out);
        // SAFETY: the value was built as a keyboard input above.
        let scan = unsafe { out[0].Anonymous.ki.wScan };
        assert_eq!(scan, u16::from(b' '));
    }
}
