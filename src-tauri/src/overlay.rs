//! The small always-on-top pill that shows the live transcript. It never takes the focus, so typing
//! keeps going into the window the user is working in.

use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, SetWindowLongPtrW, ShowWindowAsync, GWL_EXSTYLE,
    SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use crate::chrome;
use crate::settings::Provider;

const LABEL: &str = "overlay";
/// Gap between the pill window and the taskbar, in logical pixels.
const BOTTOM_GAP: f64 = 16.0;
/// Pill size in logical pixels; an error gets room for up to four lines of message, or three
/// lines of message and two smaller lines of untyped text.
const WIDTH: f64 = 520.0;
const HEIGHT: f64 = 56.0;
const ERROR_HEIGHT: f64 = 120.0;
/// Corner radius of the pill in logical pixels. The window is clipped to this capsule, the same
/// shape the page draws (`--radius-bar-window` in ui/tokens.css; a test keeps the two equal).
const RADIUS: f64 = 28.0;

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

/// Never activate, never appear in Alt+Tab. Re-applied on every show because Tauri may rewrite styles.
fn apply_styles(hwnd: HWND) {
    // SAFETY: hwnd belongs to our own live overlay window.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            style | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize,
        );
    }
}

pub fn prepare(app: &AppHandle) {
    if let Some(window) = window(app) {
        // No OS blur: the accent acrylic ignores the region and fills the window rectangle
        // (build 26300), so the bar is the page's own dense capsule, clipped by `clip`.
        chrome::hide_frame(&window);
        if let Some(hwnd) = chrome::hwnd(&window) {
            apply_styles(hwnd);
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

/// Sets the pill height and puts it at the bottom centre of the work area. Runs on the main
/// thread; moving to a monitor with another scale resizes the window again, and `refit` then
/// follows from the window event.
fn place(window: &WebviewWindow, height: f64, anchor: Anchor) {
    let _ = window.set_size(LogicalSize::new(WIDTH, height));
    position(window, anchor);
    clip(window);
}

/// Region and position from the window's actual size and scale, after any resize or scale change
/// (main.rs calls it from the overlay's window events, on the main thread).
pub fn refit(app: &AppHandle) {
    if let Some(window) = window(app) {
        clip(&window);
        position(&window, Anchor::Itself);
    }
}

/// Clips the window to the capsule at its current size and scale.
fn clip(window: &WebviewWindow) {
    let Ok(size) = window.outer_size() else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let width = i32::try_from(size.width).unwrap_or(0);
    let height = i32::try_from(size.height).unwrap_or(0);
    if let Some(hwnd) = chrome::hwnd(window) {
        clip_to_capsule(hwnd, width, height, scale);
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
    let scale = window.scale_factor().unwrap_or(1.0);
    let width = i32::try_from(size.width).unwrap_or(0);
    let height = i32::try_from(size.height).unwrap_or(0);
    let x = work_area.left + (work_area.right - work_area.left - width) / 2;
    let y = work_area.bottom - height - (BOTTOM_GAP * scale) as i32;
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// Diameter of the region's corner ellipse in physical pixels.
fn corner_diameter(scale: f64) -> i32 {
    (RADIUS * 2.0 * scale).round() as i32
}

/// Clips the window to the capsule the page draws, so the transparent corners of the rectangle
/// take no clicks and show nothing. With `chrome::hide_frame` (no DWM rounding, no border) and no
/// accent acrylic, the region clips the window cleanly (measured on build 26300, 2026-12-04).
fn clip_to_capsule(hwnd: HWND, width: i32, height: i32, scale: f64) {
    let diameter = corner_diameter(scale);
    // SAFETY: hwnd belongs to our own live overlay window. On success the system owns the region;
    // on failure it is still ours and is deleted here.
    unsafe {
        // The right and bottom edges of the region are exclusive, hence the + 1.
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, diameter, diameter);
        if region.is_null() {
            return;
        }
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

/// Runs `job` with the overlay window on the main thread, where its size, region and position
/// are changed (the callers run on session threads).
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
        place(window, HEIGHT, Anchor::ActiveWindow);
        if let Some(hwnd) = chrome::hwnd(window) {
            apply_styles(hwnd);
            // SAFETY: hwnd belongs to our own live overlay window.
            unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
        }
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

pub fn emit(app: &AppHandle, view: View) {
    // A new session starts with show(), which restores the normal height.
    if view.phase == "error" {
        on_main_thread(app, |window| place(window, ERROR_HEIGHT, Anchor::Itself));
    }
    let _ = app.emit_to(LABEL, "overlay://state", view);
}

pub fn emit_level(app: &AppHandle, level: f32) {
    let _ = app.emit_to(LABEL, "overlay://level", level);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_follows_the_display_scale() {
        assert_eq!(corner_diameter(1.0), 56);
        assert_eq!(corner_diameter(1.25), 70);
        assert_eq!(corner_diameter(1.5), 84);
    }

    #[test]
    fn window_region_matches_the_drawn_capsule() {
        let tokens = include_str!("../../ui/tokens.css");
        let expected = format!("--radius-bar-window: {RADIUS}px;");
        assert!(
            tokens.contains(&expected),
            "ui/tokens.css must contain {expected:?}"
        );
        // The pill is a full capsule at its normal height.
        assert!((HEIGHT - 2.0 * RADIUS).abs() < f64::EPSILON);
    }

    /// Alphas of the smoky stops (rgba(10, 12, 18, a)) in the token `name` of ui/tokens.css.
    fn shade_alphas(tokens: &str, name: &str) -> Vec<f64> {
        let start = tokens
            .find(&format!("{name}:"))
            .unwrap_or_else(|| panic!("ui/tokens.css has no {name}"));
        let value = &tokens[start..];
        let value = &value[..value.find(';').unwrap_or(value.len())];
        value
            .split("rgba(10, 12, 18, ")
            .skip(1)
            .filter_map(|rest| rest.split(')').next()?.trim().parse().ok())
            .collect()
    }

    #[test]
    fn capsule_hides_the_page_behind_it() {
        // The bar has no OS blur (2026-12-04, the owner chose the capsule), so text behind it reads
        // through unless its own fill is dense. At 0.70 to 0.90 the lines of a white page still
        // read through the real bar (evidence/real5-white-en-bar-listening.png), and at 0.82 to 0.92
        // still faintly (real6-white-en-bar-listening.png), so every stop has
        // its own floor: top rim, text band (two stops), bottom rim.
        let tokens = include_str!("../../ui/tokens.css");
        let floors = [
            ("--capsule", [0.9, 0.95, 0.95, 0.92]),
            ("--capsule-tall", [0.9, 0.95, 0.95, 0.92]),
        ];
        for (name, floor) in floors {
            let alphas = shade_alphas(tokens, name);
            assert_eq!(
                alphas.len(),
                4,
                "{name}: four smoky stops expected, got {alphas:?}"
            );
            assert!(
                alphas.iter().zip(floor).all(|(&alpha, min)| alpha >= min),
                "{name}: the stops must be at least {floor:?}, got {alphas:?}"
            );
        }
    }
}
