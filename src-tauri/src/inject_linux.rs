//! Linux stand-in for the Win32 keyboard: the same INPUT shapes the typing code builds, sent with
//! an external tool (ydotool, wtype or xdotool, the first that works). Wayland does not tell an app
//! which window has the focus, so the focused window is always "the target".
#![allow(
    non_camel_case_types,
    non_snake_case,
    dead_code,
    clippy::upper_case_acronyms
)]

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::inject::{Keyboard, WindowId};

pub type VIRTUAL_KEY = u16;
pub type KEYBD_EVENT_FLAGS = u32;
pub const INPUT_KEYBOARD: u32 = 1;
pub const KEYEVENTF_KEYUP: KEYBD_EVENT_FLAGS = 0x2;
pub const KEYEVENTF_UNICODE: KEYBD_EVENT_FLAGS = 0x4;
pub const VK_BACK: VIRTUAL_KEY = 0x08;
pub const VK_RETURN: VIRTUAL_KEY = 0x0D;

#[derive(Clone, Copy)]
pub struct KEYBDINPUT {
    pub wVk: VIRTUAL_KEY,
    pub wScan: u16,
    pub dwFlags: KEYBD_EVENT_FLAGS,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[derive(Clone, Copy)]
pub union INPUT_0 {
    pub ki: KEYBDINPUT,
}

#[derive(Clone, Copy)]
pub struct INPUT {
    pub r#type: u32,
    pub Anonymous: INPUT_0,
}

/// One fixed id for "the focused window".
pub fn foreground_window() -> WindowId {
    1
}

pub fn is_typing_target(window: WindowId) -> bool {
    window != 0
}

/// What a batch of INPUT events asks for, in order.
#[derive(Debug, PartialEq)]
enum Action {
    Text(String),
    Backspace(usize),
    Enter,
}

fn actions(inputs: &[INPUT]) -> Vec<Action> {
    let mut out = Vec::new();
    let mut units: Vec<u16> = Vec::new();
    let flush = |units: &mut Vec<u16>, out: &mut Vec<Action>| {
        if !units.is_empty() {
            let text: String = char::decode_utf16(units.drain(..))
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect();
            out.push(Action::Text(text));
        }
    };
    for input in inputs {
        // SAFETY: only keyboard inputs are ever built.
        let ki = unsafe { input.Anonymous.ki };
        if ki.dwFlags & KEYEVENTF_KEYUP != 0 {
            continue;
        }
        if ki.dwFlags & KEYEVENTF_UNICODE != 0 {
            units.push(ki.wScan);
            continue;
        }
        flush(&mut units, &mut out);
        match ki.wVk {
            VK_BACK => match out.last_mut() {
                Some(Action::Backspace(n)) => *n += 1,
                _ => out.push(Action::Backspace(1)),
            },
            VK_RETURN => out.push(Action::Enter),
            _ => {}
        }
    }
    flush(&mut units, &mut out);
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tool {
    Ydotool,
    Wtype,
    Xdotool,
}

const TOOLS: [Tool; 3] = [Tool::Ydotool, Tool::Wtype, Tool::Xdotool];
/// Index into TOOLS of the tool that worked last; tried first next time.
static WORKING: AtomicUsize = AtomicUsize::new(0);

fn run(program: &str, args: &[String], stdin: Option<&str>) -> bool {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(text.as_bytes());
    }
    match child.wait_with_output() {
        Ok(output) if output.status.success() => true,
        Ok(output) => {
            eprintln!(
                "{program} failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            false
        }
        Err(_) => false,
    }
}

fn perform(tool: Tool, action: &Action) -> bool {
    let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    match (tool, action) {
        (Tool::Ydotool, Action::Text(text)) => run(
            "ydotool",
            &s(&["type", "--key-delay", "2", "--file", "-"]),
            Some(text),
        ),
        (Tool::Ydotool, Action::Backspace(n)) => {
            let keys: Vec<String> = (0..*n)
                .flat_map(|_| ["14:1".to_owned(), "14:0".to_owned()])
                .collect();
            let mut args = s(&["key", "--key-delay", "2"]);
            args.extend(keys);
            run("ydotool", &args, None)
        }
        (Tool::Ydotool, Action::Enter) => run("ydotool", &s(&["key", "28:1", "28:0"]), None),
        (Tool::Wtype, Action::Text(text)) => run("wtype", &s(&["-"]), Some(text)),
        (Tool::Wtype, Action::Backspace(n)) => {
            let mut args = Vec::new();
            for _ in 0..*n {
                args.extend(s(&["-k", "BackSpace"]));
            }
            run("wtype", &args, None)
        }
        (Tool::Wtype, Action::Enter) => run("wtype", &s(&["-k", "Return"]), None),
        (Tool::Xdotool, Action::Text(text)) => run(
            "xdotool",
            &s(&["type", "--delay", "2", "--file", "-"]),
            Some(text),
        ),
        (Tool::Xdotool, Action::Backspace(n)) => run(
            "xdotool",
            &s(&["key", "--repeat", &n.to_string(), "BackSpace"]),
            None,
        ),
        (Tool::Xdotool, Action::Enter) => run("xdotool", &s(&["key", "Return"]), None),
    }
}

/// Runs one action with the last working tool, falling back to the others.
fn perform_any(action: &Action) -> bool {
    let first = WORKING.load(Ordering::Relaxed);
    for offset in 0..TOOLS.len() {
        let index = (first + offset) % TOOLS.len();
        if perform(TOOLS[index], action) {
            WORKING.store(index, Ordering::Relaxed);
            return true;
        }
    }
    eprintln!("nothing typed: install ydotool (and start ydotoold), wtype or xdotool");
    false
}

/// The real keyboard on Linux.
pub struct SendInputKeyboard;

impl Keyboard for SendInputKeyboard {
    fn foreground(&self) -> WindowId {
        foreground_window()
    }

    fn is_typing_target(&self, window: WindowId) -> bool {
        is_typing_target(window)
    }

    /// Not readable on Wayland; the hotkey is released well before the first word is typed.
    fn modifiers_held(&self) -> bool {
        false
    }

    fn send(&self, inputs: &[INPUT]) -> usize {
        for action in actions(inputs) {
            if !perform_any(&action) {
                return 0;
            }
        }
        inputs.len()
    }

    fn pause(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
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

    #[test]
    fn inputs_become_text_backspace_and_enter() {
        let mut inputs = Vec::new();
        for unit in "hé😀".encode_utf16() {
            inputs.push(key(0, unit, KEYEVENTF_UNICODE));
            inputs.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        for _ in 0..2 {
            inputs.push(key(VK_BACK, 0, 0));
            inputs.push(key(VK_BACK, 0, KEYEVENTF_KEYUP));
        }
        inputs.push(key(VK_RETURN, 0, 0));
        inputs.push(key(VK_RETURN, 0, KEYEVENTF_KEYUP));
        assert_eq!(
            actions(&inputs),
            vec![
                Action::Text("hé😀".into()),
                Action::Backspace(2),
                Action::Enter
            ]
        );
    }
}

#[cfg(test)]
mod live {
    /// Types into the focused X window with the real tool chain; run by hand under an X server.
    #[test]
    #[ignore]
    fn types_into_the_focused_window() {
        use crate::inject::{self, Keyboard};
        let keyboard = super::SendInputKeyboard;
        let target = keyboard.foreground();
        inject::type_text(&keyboard, "hello world", target).unwrap();
        inject::backspace(&keyboard, 5, target).unwrap();
        inject::type_text(&keyboard, "Linux", target).unwrap();
        inject::press_enter(&keyboard, target).unwrap();
    }
}
