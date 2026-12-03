//! Native window chrome that Tauri does not expose: Windows 11 rounded corners.

use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};

pub fn hwnd(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|handle| handle.0 as HWND)
}

/// Asks DWM for antialiased rounded corners; undecorated windows are square by default.
/// Older Windows versions ignore the attribute, which is fine.
pub fn round_corners(window: &WebviewWindow) {
    let Some(hwnd) = hwnd(window) else { return };
    let preference = DWMWCP_ROUND;
    // SAFETY: hwnd is our live window; the pointer and size describe a valid i32 for the call.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            std::ptr::from_ref(&preference).cast(),
            std::mem::size_of_val(&preference) as u32,
        );
    }
}
