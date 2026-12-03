//! The small always-on-top pill that shows the live transcript. It never takes the focus, so typing
//! keeps going into the window the user is working in.

use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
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
/// Pill size in logical pixels; an error gets room for up to four lines.
const WIDTH: f64 = 520.0;
const HEIGHT: f64 = 56.0;
const ERROR_HEIGHT: f64 = 112.0;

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
    /// Replaces the state label, e.g. while the target window is not active.
    pub notice: Option<&'static str>,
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

    pub fn error(provider: Provider, message: String) -> Self {
        Self {
            message: Some(message),
            ..Self::new("error", provider)
        }
    }
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Never activate, never appear in Alt+Tab. Re-applied on every show because Tauri may rewrite styles.
fn apply_styles(hwnd: windows_sys::Win32::Foundation::HWND) {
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
        chrome::round_corners(&window);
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

/// Sets the pill height and puts it at the bottom centre of the work area.
fn place(window: &WebviewWindow, height: f64, anchor: Anchor) {
    let _ = window.set_size(LogicalSize::new(WIDTH, height));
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

/// Shows the overlay without stealing the focus (Tauri's own show() would activate the window).
pub fn show(app: &AppHandle) {
    let Some(window) = window(app) else { return };
    place(&window, HEIGHT, Anchor::ActiveWindow);
    if let Some(hwnd) = chrome::hwnd(&window) {
        apply_styles(hwnd);
        // SAFETY: hwnd belongs to our own live overlay window.
        unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
    }
}

pub fn hide(app: &AppHandle) {
    if let Some(hwnd) = window(app).as_ref().and_then(chrome::hwnd) {
        // SAFETY: hwnd belongs to our own live overlay window.
        unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
    }
}

pub fn emit(app: &AppHandle, view: View) {
    // A new session starts with show(), which restores the normal height.
    if view.phase == "error" {
        if let Some(window) = window(app) {
            place(&window, ERROR_HEIGHT, Anchor::Itself);
        }
    }
    let _ = app.emit_to(LABEL, "overlay://state", view);
}

pub fn emit_level(app: &AppHandle, level: f32) {
    let _ = app.emit_to(LABEL, "overlay://level", level);
}
