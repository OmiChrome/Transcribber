//! The small always-on-top pill that shows the live transcript. It never takes the focus, so typing
//! keeps going into the window the user is working in.
//!
//! The window is a fixed, fully transparent stage larger than the pill; the page draws the pill,
//! its shadow and its widening in CSS (ui/overlay.css). The whole window takes no clicks, so its
//! transparent area never blocks the window below.

use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, SetWindowLongPtrW, ShowWindowAsync, GWL_EXSTYLE,
    SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

use crate::chrome;
use crate::settings::Provider;

const LABEL: &str = "overlay";
/// Size of the transparent stage in logical pixels. It holds the pill at its widest (live text)
/// and tallest (an error) with room for its shadow on every side; the window sits on the taskbar
/// edge and the page keeps that room under the pill, so the pill floats above the taskbar. A test
/// keeps it in step with the pill tokens in ui/tokens.css.
const WIDTH: f64 = 560.0;
const HEIGHT: f64 = 176.0;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// "listening", "finishing", "done" or "error".
    pub phase: &'static str,
    pub provider: &'static str,
    /// `None` keeps what the overlay already shows.
    pub text: Option<String>,
    pub interim: Option<String>,
    pub message: Option<String>,
    /// Message key of a notice that replaces the state label, e.g. while the target window is not
    /// active; the overlay looks it up in the current language.
    pub notice: Option<&'static str>,
    /// With an error: the line with the end of the text that was recognised but not typed, shown
    /// under the message in a quieter style.
    pub untyped: Option<String>,
}

impl View {
    pub fn new(phase: &'static str, provider: Provider) -> Self {
        Self {
            phase,
            provider: provider.label(),
            text: None,
            interim: None,
            message: None,
            notice: None,
            untyped: None,
        }
    }

    pub fn with_text(mut self, text: String, interim: String) -> Self {
        self.text = Some(text);
        self.interim = Some(interim);
        self
    }

    pub fn with_notice(mut self, notice: Option<&'static str>) -> Self {
        self.notice = notice;
        self
    }

    pub fn error(provider: Provider, message: String, untyped: Option<String>) -> Self {
        Self {
            message: Some(message),
            untyped,
            ..Self::new("error", provider)
        }
    }
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// The overlay's extended window style on top of `current`: never activated, not in Alt+Tab,
/// and every click passes through to the window below (transparent and layered, the same pair
/// Tauri's `set_ignore_cursor_events` sets).
fn overlay_ex_style(current: isize) -> isize {
    current | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED) as isize
}

/// The error of a Get/SetWindowLongPtrW call: both return 0 on failure, but 0 is also a valid
/// value, so only a 0 together with a last error set (cleared before the call) is a failure.
fn style_call_error(result: isize, last_error: u32) -> Option<std::io::Error> {
    // Win32 error codes are positive; the cast keeps the code as Windows reports it.
    (result == 0 && last_error != 0).then(|| std::io::Error::from_raw_os_error(last_error as i32))
}

/// Never activate, never appear in Alt+Tab, take no clicks. Re-applied on every show because
/// Tauri may rewrite styles. A failure is logged; the window stays as it is and is still shown
/// (Tauri's own record from `set_ignore_cursor_events` keeps it click-through).
fn apply_styles(hwnd: HWND) {
    // SAFETY: hwnd belongs to our own live overlay window; SetLastError and GetLastError only
    // touch this thread's last-error value.
    unsafe {
        SetLastError(0);
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if let Some(err) = style_call_error(style, GetLastError()) {
            eprintln!("overlay style not read: {err}");
            return;
        }
        SetLastError(0);
        let previous = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, overlay_ex_style(style));
        if let Some(err) = style_call_error(previous, GetLastError()) {
            eprintln!("overlay style not set (focus or click-through may be wrong): {err}");
        }
    }
}

pub fn prepare(app: &AppHandle) {
    if let Some(window) = window(app) {
        // No DWM corner or border around the transparent stage: only the page's pill shows.
        chrome::hide_frame(&window);
        // Tauri keeps its own record of this, so a later style rewrite keeps the window
        // click-through; `apply_styles` sets the same bits on every show as well.
        if let Err(err) = window.set_ignore_cursor_events(true) {
            eprintln!("overlay not made click-through: {err}");
        }
        match chrome::hwnd(&window) {
            Some(hwnd) => apply_styles(hwnd),
            None => eprintln!("overlay style not set: no window handle"),
        }
    }
}

/// Where the pill goes: the monitor of the active window when it appears, its own monitor when
/// it only changes size.
#[derive(Clone, Copy)]
enum Anchor {
    ActiveWindow,
    Itself,
}

/// Sets the stage size and puts it at the bottom centre of the work area. Runs on the main
/// thread; moving to a monitor with another scale resizes the window again, and `refit` then
/// follows from the window event.
fn place(window: &WebviewWindow, anchor: Anchor) {
    let _ = window.set_size(LogicalSize::new(WIDTH, HEIGHT));
    position(window, anchor);
}

/// Position from the window's actual size and scale, after any resize or scale change (main.rs
/// calls it from the overlay's window events, on the main thread).
pub fn refit(app: &AppHandle) {
    if let Some(window) = window(app) {
        position(&window, Anchor::Itself);
    }
}

/// Puts the window at the bottom centre of the work area of the anchor's monitor.
fn position(window: &WebviewWindow, anchor: Anchor) {
    let reference = match anchor {
        Anchor::ActiveWindow => None,
        Anchor::Itself => chrome::hwnd(window),
    };
    // SAFETY: plain Win32 queries; MONITORINFO is zero-initialised with cbSize set as required.
    let work_area = unsafe {
        let monitor = match reference {
            Some(own) => MonitorFromWindow(own, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY),
        };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        info.rcWork
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    let width = i32::try_from(size.width).unwrap_or(0);
    let height = i32::try_from(size.height).unwrap_or(0);
    let x = work_area.left + (work_area.right - work_area.left - width) / 2;
    let y = work_area.bottom - height;
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// Runs `job` with the overlay window on the main thread, where its size and position are changed (the callers run on session threads).
fn on_main_thread(app: &AppHandle, job: impl FnOnce(&WebviewWindow) + Send + 'static) {
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        if let Some(window) = window(&handle) {
            job(&window);
        }
    });
    if let Err(err) = result {
        eprintln!("overlay not updated: {err}");
    }
}

/// Shows the overlay without stealing the focus (Tauri's own show() would activate the window).
pub fn show(app: &AppHandle) {
    on_main_thread(app, |window| {
        place(window, Anchor::ActiveWindow);
        let Some(hwnd) = chrome::hwnd(window) else {
            eprintln!("overlay not shown: no window handle");
            return;
        };
        apply_styles(hwnd);
        // SAFETY: hwnd belongs to our own live overlay window.
        unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
    });
    // The page draws the meter only while it is visible.
    let _ = app.emit_to(LABEL, "overlay://visible", true);
}

pub fn hide(app: &AppHandle) {
    on_main_thread(app, |window| {
        if let Some(hwnd) = chrome::hwnd(window) {
            // SAFETY: hwnd belongs to our own live overlay window.
            unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
        }
    });
    let _ = app.emit_to(LABEL, "overlay://visible", false);
}

/// The stage is large enough for every state (an error included), so a new state never resizes
/// the window; the page reshapes the pill.
pub fn emit(app: &AppHandle, view: View) {
    let _ = app.emit_to(LABEL, "overlay://state", view);
}

pub fn emit_level(app: &AppHandle, level: f32) {
    let _ = app.emit_to(LABEL, "overlay://level", level);
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{WS_EX_LAYERED, WS_EX_TRANSPARENT};

    const TOKENS: &str = include_str!("../../ui/tokens.css");

    /// The value of the custom property `name` in ui/tokens.css.
    fn token(name: &str) -> &'static str {
        let start = TOKENS
            .find(&format!("{name}:"))
            .unwrap_or_else(|| panic!("ui/tokens.css has no {name}"));
        let value = &TOKENS[start + name.len() + 1..];
        value[..value.find(';').unwrap_or(value.len())].trim()
    }

    /// A token in CSS pixels.
    fn px(name: &str) -> f64 {
        let value = token(name);
        value
            .strip_suffix("px")
            .and_then(|number| number.trim().parse().ok())
            .unwrap_or_else(|| panic!("{name} is not a px value: {value:?}"))
    }

    #[test]
    fn a_zero_result_is_a_failure_only_with_a_last_error() {
        // APP.md: failures are logged with their cause. 0 is a valid previous style (no bits set),
        // so it is not a failure unless Windows set the last error.
        assert!(style_call_error(0, 0).is_none());
        assert!(style_call_error(0x100, 5).is_none());
        let err = style_call_error(0, 1400).map(|err| err.raw_os_error());
        assert_eq!(
            err,
            Some(Some(1400)),
            "ERROR_INVALID_WINDOW_HANDLE must be reported"
        );
    }

    #[test]
    fn overlay_takes_no_clicks_and_never_activates() {
        // The window is larger than the pill and transparent around it (AC-09): a click anywhere
        // in it, the transparent area included, must reach the window below, and it never takes
        // the focus or shows in Alt+Tab. Bits already set stay set.
        let style = overlay_ex_style(0x100);
        for (bit, name) in [
            (WS_EX_TRANSPARENT, "WS_EX_TRANSPARENT"),
            (WS_EX_LAYERED, "WS_EX_LAYERED"),
            (WS_EX_NOACTIVATE, "WS_EX_NOACTIVATE"),
            (WS_EX_TOOLWINDOW, "WS_EX_TOOLWINDOW"),
        ] {
            assert_ne!(style & bit as isize, 0, "the overlay style lacks {name}");
        }
        assert_ne!(style & 0x100, 0, "an existing style bit was dropped");
    }

    #[test]
    fn pill_is_a_dark_capsule_at_most_44px_tall() {
        // AC-07: a near-black capsule (fill darker than #222222, opaque) at most 44 px tall at
        // 100 % scale.
        assert!(
            px("--pill-height") <= 44.0,
            "--pill-height must be at most 44px"
        );
        let fill = token("--pill-fill");
        let hex = fill
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6)
            .unwrap_or_else(|| {
                panic!("--pill-fill must be an opaque #rrggbb colour, got {fill:?}")
            });
        let channels: Vec<u8> = (0..3)
            .filter_map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok())
            .collect();
        assert!(
            channels.len() == 3 && channels.iter().all(|&channel| channel < 0x22),
            "--pill-fill {fill} is not darker than #222222"
        );
    }

    #[test]
    fn pill_and_its_shadow_fit_inside_the_overlay_window() {
        // The page draws the pill and its shadow inside a fixed, transparent window; at its
        // widest (live text) and tallest (an error) neither may be cut by the window's edge.
        let room = px("--pill-shadow-room");
        let widest = px("--pill-max-width") + 2.0 * room;
        let tallest = px("--pill-error-max-height") + 2.0 * room;
        assert!(
            widest <= WIDTH,
            "the widest pill needs {widest} px, the window is {WIDTH}"
        );
        assert!(
            tallest <= HEIGHT,
            "the tallest pill needs {tallest} px, the window is {HEIGHT}"
        );
    }
}
