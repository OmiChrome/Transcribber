//! The small always-on-top pill that shows the live transcript. It never takes the focus, so typing
//! keeps going into the window the user is working in.
//!
//! The window is a fixed, fully transparent stage larger than the pill; the page draws the pill,
//! its shadow and its widening in CSS (ui/overlay.css). The whole window takes no clicks, so its
//! transparent area never blocks the window below.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, IsWindowVisible, SetWindowLongPtrW, SetWindowPos,
    ShowWindowAsync, GWL_EXSTYLE, HWND_TOPMOST, SET_WINDOW_POS_FLAGS, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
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
/// How often the visible pill is put back on top of every other always-on-top window.
const KEEP_ON_TOP_EVERY: Duration = Duration::from_millis(250);

/// Counts every show and hide; what one show started stops once it changes.
static SHOWINGS: AtomicU64 = AtomicU64::new(0);
/// Whether the last call was a show (true) or a hide.
static SHOWN: AtomicBool = AtomicBool::new(false);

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

    /// Whether the user has to see this view: an error, or a notice such as the wait for the
    /// target window. It brings the pill up even when the pill is switched off.
    pub fn needs_user(&self) -> bool {
        self.phase == "error" || self.notice.is_some()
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

/// Shows the overlay on top of every other window without stealing the focus (Tauri's own show()
/// would activate the window), and keeps it on top while it is visible.
pub fn show(app: &AppHandle) {
    SHOWN.store(true, Ordering::SeqCst);
    let showing = SHOWINGS.fetch_add(1, Ordering::SeqCst) + 1;
    on_main_thread(app, |window| {
        place(window, Anchor::ActiveWindow);
        let Some(hwnd) = chrome::hwnd(window) else {
            eprintln!("overlay not shown: no window handle");
            return;
        };
        apply_styles(hwnd);
        show_on_top(hwnd);
    });
    // The page draws the meter only while it is visible.
    let _ = app.emit_to(LABEL, "overlay://visible", true);
    keep_on_top(app.clone(), showing);
}

/// The flags that put a window on top of the always-on-top windows without activating, moving or
/// resizing it; `show` also makes it visible.
fn on_top_flags(show: bool) -> SET_WINDOW_POS_FLAGS {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    if show {
        flags | SWP_SHOWWINDOW
    } else {
        flags
    }
}

/// Moves the pill to the top of the always-on-top windows (and shows it with `show`), never
/// activating it. Showing alone keeps a window where it was in the z-order, so every
/// always-on-top window raised since (Discord's, for example) would cover the pill.
fn put_on_top(hwnd: HWND, show: bool) -> Result<(), std::io::Error> {
    // SAFETY: hwnd belongs to our own live window.
    let done = unsafe { SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, on_top_flags(show)) };
    if done == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Shows the pill on top of every other window without activating it.
fn show_on_top(hwnd: HWND) {
    if let Err(err) = put_on_top(hwnd, true) {
        eprintln!("overlay not put on top: {err}");
        // Shown at least, where it was in the z-order.
        // SAFETY: hwnd belongs to our own live overlay window.
        unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
    }
}

/// Whether `showing` is still the latest show, with no hide since.
fn is_current(showing: u64) -> bool {
    SHOWINGS.load(Ordering::SeqCst) == showing
}

/// While this showing lasts, puts the pill back on top a few times a second: an always-on-top
/// window raised during a dictation would otherwise cover it.
fn keep_on_top(app: AppHandle, showing: u64) {
    let started = std::thread::Builder::new()
        .name("overlay-on-top".to_owned())
        .spawn(move || {
            while {
                std::thread::sleep(KEEP_ON_TOP_EVERY);
                is_current(showing)
            } {
                on_main_thread(&app, move |window| {
                    // Checked again on the main thread, where hide runs too.
                    if !is_current(showing) {
                        return;
                    }
                    let Some(hwnd) = chrome::hwnd(window) else {
                        return;
                    };
                    // SAFETY: hwnd belongs to our own live overlay window.
                    if unsafe { IsWindowVisible(hwnd) } != 0 {
                        // Without SWP_SHOWWINDOW: this never shows a hidden pill.
                        let _ = put_on_top(hwnd, false);
                    }
                });
            }
        });
    if let Err(err) = started {
        eprintln!("overlay not kept on top: {err}");
    }
}

/// Whether the pill is shown or about to be: the last call was `show`, not `hide`.
pub fn is_shown() -> bool {
    SHOWN.load(Ordering::SeqCst)
}

pub fn hide(app: &AppHandle) {
    SHOWN.store(false, Ordering::SeqCst);
    let hiding = SHOWINGS.fetch_add(1, Ordering::SeqCst) + 1;
    on_main_thread(app, move |window| {
        // A show that ran on the main thread before this queued hide belongs to a new dictation.
        if !is_current(hiding) {
            return;
        }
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

    #[test]
    fn errors_and_notices_need_the_user_and_the_normal_course_does_not() {
        let error = View::error(Provider::Claude, "Keine Verbindung".to_owned(), None);
        assert!(error.needs_user());
        let waiting =
            View::new("finishing", Provider::Codex).with_notice(Some("overlay.switchBack"));
        assert!(waiting.needs_user());
        for phase in ["listening", "finishing", "done"] {
            let view =
                View::new(phase, Provider::Claude).with_text("Hallo".to_owned(), "Welt".to_owned());
            assert!(!view.needs_user(), "{phase}");
        }
    }
    use windows_sys::Win32::UI::WindowsAndMessaging::{WS_EX_LAYERED, WS_EX_TRANSPARENT};

    const TOKENS: &str = include_str!("../../ui/tokens.css");

    /// A hidden, always-on-top 1x1 tool window far off screen that never activates; it stands in
    /// for the pill or for another app's always-on-top window.
    struct TestWindow(HWND);

    impl TestWindow {
        fn new() -> Self {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, WS_EX_TOPMOST, WS_POPUP,
            };
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: a predefined window class, a NUL-terminated class name, no parent or menu.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP,
                    -32000,
                    -32000,
                    1,
                    1,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(
                !hwnd.is_null(),
                "test window not created: {}",
                std::io::Error::last_os_error()
            );
            Self(hwnd)
        }

        /// Another app bringing its always-on-top window to the front.
        fn raise(&self) {
            let raised;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
            };
            // SAFETY: our own live test window.
            unsafe {
                raised = SetWindowPos(
                    self.0,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
            assert_ne!(
                raised,
                0,
                "test window not raised: {}",
                std::io::Error::last_os_error()
            );
            assert!(self.visible(), "test window not shown");
        }

        fn visible(&self) -> bool {
            use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
            // SAFETY: our own live test window.
            unsafe { IsWindowVisible(self.0) != 0 }
        }

        /// Whether this window is above `other` in the z-order. EnumWindows lists the top-level
        /// windows from the top down and copes with windows that close meanwhile.
        fn above(&self, other: &TestWindow) -> bool {
            use windows_sys::Win32::Foundation::{BOOL, LPARAM};
            use windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows;
            unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
                // SAFETY: `list` is the Vec passed below, alive for the whole EnumWindows call.
                unsafe { (*(list as *mut Vec<HWND>)).push(hwnd) };
                1
            }
            let mut order: Vec<HWND> = Vec::new();
            // SAFETY: the callback only pushes into `order`, which outlives the call.
            unsafe { EnumWindows(Some(collect), &mut order as *mut Vec<HWND> as LPARAM) };
            let position = |hwnd| order.iter().position(|&listed| listed == hwnd);
            match (position(self.0), position(other.0)) {
                (Some(mine), Some(theirs)) => mine < theirs,
                _ => panic!("a test window is missing from the z-order"),
            }
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
            // SAFETY: our own test window, destroyed once.
            unsafe { DestroyWindow(self.0) };
        }
    }

    /// The tests with real windows run one at a time.
    static WINDOWS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        WINDOWS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn showing_the_pill_puts_it_above_always_on_top_windows_raised_since() {
        let _windows = one_at_a_time();
        // The owner, 2026-12-06: "Es muss sich immer ganz on top legen" (e.g. over Discord). The
        // pill is created at start and hidden between dictations; any always-on-top window raised
        // in the meantime must not cover it when it shows again.
        let pill = TestWindow::new();
        let other = TestWindow::new();
        other.raise();
        assert!(
            other.above(&pill),
            "precondition: the other window starts above the pill"
        );
        show_on_top(pill.0);
        assert!(pill.visible(), "the pill is not shown");
        assert!(
            pill.above(&other),
            "the pill shows under an always-on-top window raised before it"
        );
    }

    #[test]
    fn keeping_on_top_raises_the_visible_pill_and_never_shows_a_hidden_one() {
        let _windows = one_at_a_time();
        // Another always-on-top window raised while the pill is visible goes back under it on the
        // next keep-on-top step; a hidden pill stays hidden.
        let pill = TestWindow::new();
        show_on_top(pill.0);
        let other = TestWindow::new();
        other.raise();
        assert!(
            other.above(&pill),
            "precondition: the other window was raised over the pill"
        );
        put_on_top(pill.0, false).expect("SetWindowPos");
        assert!(
            pill.above(&other),
            "the visible pill was not put back on top"
        );

        let hidden = TestWindow::new();
        put_on_top(hidden.0, false).expect("SetWindowPos");
        assert!(!hidden.visible(), "keeping on top showed a hidden pill");
    }

    #[test]
    fn putting_on_top_never_activates_moves_or_resizes() {
        for show in [false, true] {
            let flags = on_top_flags(show);
            for (bit, name) in [
                (SWP_NOACTIVATE, "SWP_NOACTIVATE"),
                (SWP_NOMOVE, "SWP_NOMOVE"),
                (SWP_NOSIZE, "SWP_NOSIZE"),
            ] {
                assert_ne!(flags & bit, 0, "show={show}: {name} missing");
            }
            assert_eq!(flags & SWP_SHOWWINDOW != 0, show, "show={show}");
        }
    }

    #[test]
    fn a_hide_or_a_new_show_ends_the_keeping_on_top_of_a_showing() {
        let showing = SHOWINGS.fetch_add(1, Ordering::SeqCst) + 1;
        assert!(is_current(showing));
        SHOWINGS.fetch_add(1, Ordering::SeqCst);
        assert!(!is_current(showing), "an older showing kept going");
    }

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
