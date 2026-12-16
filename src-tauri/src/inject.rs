//! Types text into the window that has the keyboard focus (SendInput with KEYEVENTF_UNICODE) and
//! deletes with Backspace, checking before every batch that it is still the intended window. The
//! clipboard is never touched.

#[cfg(windows)]
use std::mem::size_of;
#[cfg(windows)]
use std::thread::sleep;
use std::time::Duration;

#[cfg(windows)]
use windows_sys::Win32::Foundation::HWND;
#[cfg(windows)]
pub use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_LWIN, VK_MENU,
    VK_RETURN, VK_RWIN, VK_SHIFT,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
};

#[cfg(not(windows))]
#[allow(unused_imports)]
pub use crate::inject_linux::{foreground_window, is_typing_target};
#[cfg(not(windows))]
pub use crate::inject_linux::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_RETURN,
};

/// Identifies a top-level window (its HWND as a number, so it can cross threads).
pub type WindowId = isize;

/// The window that currently receives keyboard input.
#[cfg(windows)]
pub fn foreground_window() -> WindowId {
    // SAFETY: GetForegroundWindow has no preconditions.
    unsafe { GetForegroundWindow() as WindowId }
}

/// Shell surfaces that take the focus but never take dictated text.
#[cfg(windows)]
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
#[cfg(windows)]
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

/// Why typing or deleting stopped before the end. `typed` counts the bytes of text typed, or for
/// [`backspace`] the Backspaces sent, before the stop.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// Windows rejected the input (UIPI: the target runs elevated) after `typed`.
    Blocked { typed: usize },
    /// Another window came to the front after `typed`.
    TargetLost { typed: usize },
    /// A modifier key went down during a correction, after `typed` Backspaces.
    KeysHeld { typed: usize },
}

/// The keyboard as a dictation uses it: the foreground window, the modifier keys and SendInput.
/// `SendInputKeyboard` is the real one; tests use a fake, so no test sends real input. Typing,
/// Backspace and Enter are built on top of it by the functions below.
pub trait Keyboard: Send + Sync {
    /// The window that currently receives keyboard input.
    fn foreground(&self) -> WindowId;
    /// See [`is_typing_target`].
    fn is_typing_target(&self, window: WindowId) -> bool;
    /// True while Ctrl, Alt, Shift or Win is held.
    fn modifiers_held(&self) -> bool;
    /// Inserts the events in order; returns how many of them Windows accepted.
    fn send(&self, inputs: &[INPUT]) -> usize;
    /// Waits between batches and while polling the modifier keys.
    fn pause(&self, duration: Duration);
}

/// The real keyboard.
#[cfg(windows)]
pub struct SendInputKeyboard;

#[cfg(windows)]
impl Keyboard for SendInputKeyboard {
    fn foreground(&self) -> WindowId {
        foreground_window()
    }

    fn is_typing_target(&self, window: WindowId) -> bool {
        is_typing_target(window)
    }

    fn modifiers_held(&self) -> bool {
        let modifiers = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN];
        // SAFETY: GetAsyncKeyState only reads the key state for a valid virtual-key code.
        modifiers
            .iter()
            .any(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000 != 0)
    }

    fn send(&self, inputs: &[INPUT]) -> usize {
        if inputs.is_empty() {
            return 0;
        }
        // SAFETY: the pointer and length describe a live slice of fully initialised INPUT values.
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            )
        };
        sent as usize
    }

    fn pause(&self, duration: Duration) {
        sleep(duration);
    }
}

/// True when Windows accepted every event (UIPI rejects input to elevated windows).
fn send_all(keyboard: &dyn Keyboard, inputs: &[INPUT]) -> bool {
    inputs.is_empty() || keyboard.send(inputs) == inputs.len()
}

/// Bytes of `part` whose key presses all landed when Windows accepted `accepted` of its events
/// (key down and up for each UTF-16 unit, as `push_char` builds them).
fn landed_bytes(part: &str, accepted: usize) -> usize {
    let mut events = 0;
    let mut bytes = 0;
    for ch in part.chars() {
        events += 2 * ch.len_utf16();
        if events > accepted {
            break;
        }
        bytes += ch.len_utf8();
    }
    bytes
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

/// Types `text` into `target`; the foreground window is checked before every batch, so a window
/// that comes to the front in the middle of a long text gets nothing.
pub fn type_text(keyboard: &dyn Keyboard, text: &str, target: WindowId) -> Result<(), Stop> {
    let mut batch = Vec::with_capacity(CHARS_PER_BATCH * 4);
    for (start, part) in batches(text) {
        if keyboard.foreground() != target {
            return Err(Stop::TargetLost { typed: start });
        }
        batch.clear();
        for ch in part.chars() {
            push_char(ch, &mut batch);
        }
        let accepted = keyboard.send(&batch);
        if accepted < batch.len() {
            // SendInput reports how many events it inserted; count the whole presses among them.
            return Err(Stop::Blocked {
                typed: start + landed_bytes(part, accepted),
            });
        }
        keyboard.pause(Duration::from_millis(2));
    }
    Ok(())
}

/// Backspaces per SendInput call, the same batch size as typing.
const BACKSPACES_PER_BATCH: usize = CHARS_PER_BATCH;

/// Presses Backspace `count` times (key down and up each) in `target`. Before every batch the
/// foreground window and the modifier keys are checked: a window that comes to the front gets no
/// Backspace, and a modifier key that goes down (Ctrl+Backspace deletes a word) stops it.
pub fn backspace(keyboard: &dyn Keyboard, count: usize, target: WindowId) -> Result<(), Stop> {
    let mut sent = 0;
    let mut batch = Vec::with_capacity(BACKSPACES_PER_BATCH * 2);
    while sent < count {
        if keyboard.foreground() != target {
            return Err(Stop::TargetLost { typed: sent });
        }
        if keyboard.modifiers_held() {
            return Err(Stop::KeysHeld { typed: sent });
        }
        let now = (count - sent).min(BACKSPACES_PER_BATCH);
        batch.clear();
        for _ in 0..now {
            batch.push(key(VK_BACK, 0, 0));
            batch.push(key(VK_BACK, 0, KEYEVENTF_KEYUP));
        }
        let accepted = keyboard.send(&batch);
        if accepted < batch.len() {
            // Whole presses only: a key down counts once its key up landed too.
            return Err(Stop::Blocked {
                typed: sent + accepted / 2,
            });
        }
        sent += now;
        keyboard.pause(Duration::from_millis(2));
    }
    Ok(())
}

pub fn press_enter(keyboard: &dyn Keyboard, target: WindowId) -> Result<(), Stop> {
    if keyboard.foreground() != target {
        return Err(Stop::TargetLost { typed: 0 });
    }
    if send_all(
        keyboard,
        &[key(VK_RETURN, 0, 0), key(VK_RETURN, 0, KEYEVENTF_KEYUP)],
    ) {
        Ok(())
    } else {
        Err(Stop::Blocked { typed: 0 })
    }
}

/// How often the modifier keys are polled while waiting for their release.
const MODIFIER_POLL: Duration = Duration::from_millis(10);

/// Waits until Ctrl, Alt, Shift and Win are released, so typed characters are not read as shortcuts
/// (the toggle hotkey is usually still held when the recording stops). True once they are
/// released, false if one is still held after `timeout`.
pub fn wait_for_modifiers_released(keyboard: &dyn Keyboard, timeout: Duration) -> bool {
    let polls = timeout.as_millis() / MODIFIER_POLL.as_millis();
    for _ in 0..polls {
        if !keyboard.modifiers_held() {
            return true;
        }
        keyboard.pause(MODIFIER_POLL);
    }
    !keyboard.modifiers_held()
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

    use std::sync::Mutex;

    /// A keyboard that records the batches it is given and never sends real input. The window
    /// stays in front for `active_checks` foreground checks, then another one is. Each send
    /// accepts `accept` events (all of them when `None`).
    struct Recorder {
        active_checks: usize,
        checks: Mutex<usize>,
        accept: Option<usize>,
        /// A modifier key is held once this many batches were sent.
        keys_down_after: Option<usize>,
        sent: Mutex<Vec<Vec<INPUT>>>,
    }

    impl Recorder {
        fn new(active_checks: usize, accept: Option<usize>) -> Self {
            Self {
                active_checks,
                checks: Mutex::new(0),
                accept,
                keys_down_after: None,
                sent: Mutex::new(Vec::new()),
            }
        }
    }

    impl Keyboard for Recorder {
        fn foreground(&self) -> WindowId {
            let mut checks = self.checks.lock().unwrap();
            *checks += 1;
            if *checks <= self.active_checks {
                1
            } else {
                2
            }
        }

        fn is_typing_target(&self, window: WindowId) -> bool {
            window != 0
        }

        fn modifiers_held(&self) -> bool {
            self.keys_down_after
                .is_some_and(|sends| self.sent.lock().unwrap().len() >= sends)
        }

        fn send(&self, inputs: &[INPUT]) -> usize {
            self.sent.lock().unwrap().push(inputs.to_vec());
            self.accept.unwrap_or(inputs.len()).min(inputs.len())
        }

        fn pause(&self, _duration: Duration) {}
    }

    /// Runs `backspace` on a recorder; returns the result and the batches sent.
    fn run_backspace(
        count: usize,
        active_checks: usize,
        accepted: bool,
    ) -> (Result<(), Stop>, Vec<Vec<INPUT>>) {
        let recorder = Recorder::new(active_checks, (!accepted).then_some(0));
        let result = backspace(&recorder, count, 1);
        (result, recorder.sent.into_inner().unwrap())
    }

    #[test]
    fn backspace_sends_key_down_and_up_in_batches() {
        let (result, sent) = run_backspace(70, usize::MAX, true);
        assert_eq!(result, Ok(()));
        let sizes: Vec<usize> = sent.iter().map(Vec::len).collect();
        assert_eq!(
            sizes,
            [64, 64, 12],
            "32 Backspaces per batch, down and up each"
        );
        for input in sent.iter().flatten() {
            // SAFETY: every input was built as a keyboard input.
            let ki = unsafe { input.Anonymous.ki };
            assert_eq!(ki.wVk, VK_BACK);
            assert_eq!(
                ki.dwFlags & KEYEVENTF_UNICODE,
                0,
                "a virtual key, not a character"
            );
        }
        // SAFETY: as above.
        let (down, up) = unsafe { (sent[0][0].Anonymous.ki, sent[0][1].Anonymous.ki) };
        assert_eq!(down.dwFlags & KEYEVENTF_KEYUP, 0);
        assert_eq!(up.dwFlags & KEYEVENTF_KEYUP, KEYEVENTF_KEYUP);
    }

    #[test]
    fn backspace_stops_before_a_batch_when_the_window_is_lost() {
        let (result, sent) = run_backspace(70, 1, true);
        assert_eq!(result, Err(Stop::TargetLost { typed: 32 }));
        assert_eq!(sent.len(), 1, "no batch after the window was lost");
        let (result, sent) = run_backspace(5, 0, true);
        assert_eq!(result, Err(Stop::TargetLost { typed: 0 }));
        assert!(sent.is_empty());
    }

    #[test]
    fn backspace_reports_blocked_input() {
        let (result, sent) = run_backspace(40, usize::MAX, false);
        assert_eq!(result, Err(Stop::Blocked { typed: 0 }));
        assert_eq!(sent.len(), 1);
    }

    #[test]
    fn zero_backspaces_send_nothing() {
        let (result, sent) = run_backspace(0, 0, true);
        assert_eq!(result, Ok(()));
        assert!(sent.is_empty());
    }

    // N4b (2026-12-05): modifier keys between Backspace batches, partly accepted batches.

    #[test]
    fn backspace_stops_when_a_modifier_key_goes_down_between_batches() {
        let mut recorder = Recorder::new(usize::MAX, None);
        recorder.keys_down_after = Some(1);
        let result = backspace(&recorder, 70, 1);
        assert_eq!(result, Err(Stop::KeysHeld { typed: 32 }));
        assert_eq!(
            recorder.sent.into_inner().unwrap().len(),
            1,
            "no Backspace batch after Ctrl, Alt, Shift or Win went down"
        );
    }

    #[test]
    fn a_partly_accepted_typing_batch_counts_whole_characters() {
        // 5 of 10 events: "G" and "r" (down and up each) landed, the "ü" only half.
        let recorder = Recorder::new(usize::MAX, Some(5));
        assert_eq!(
            type_text(&recorder, "Grüße", 1),
            Err(Stop::Blocked { typed: 2 })
        );
        // A character outside the BMP is two UTF-16 units, four events.
        let recorder = Recorder::new(usize::MAX, Some(4));
        assert_eq!(
            type_text(&recorder, "a\u{1F600}b", 1),
            Err(Stop::Blocked { typed: 1 })
        );
        let recorder = Recorder::new(usize::MAX, Some(6));
        assert_eq!(
            type_text(&recorder, "a\u{1F600}b", 1),
            Err(Stop::Blocked { typed: 5 })
        );
    }

    #[test]
    fn a_partly_accepted_backspace_batch_counts_whole_presses() {
        let recorder = Recorder::new(usize::MAX, Some(7));
        assert_eq!(backspace(&recorder, 10, 1), Err(Stop::Blocked { typed: 3 }));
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
