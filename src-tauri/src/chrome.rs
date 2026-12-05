//! Native window chrome that Tauri does not expose: Windows 11 rounded corners for the settings
//! window and a frameless overlay stage (no DWM corners or border around it).

use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWINDOWATTRIBUTE,
};

/// What the overlay asks DWM for (attribute, 32-bit value), so nothing of the window frame shows
/// around its transparent stage: square corners and no border. Measured on build 26300
/// (2026-12-04): with these two, DWM draws no edge around the window rectangle.
pub const NO_FRAME: [(DWMWINDOWATTRIBUTE, u32); 2] = [
    (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32),
    (DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE),
];

pub fn hwnd(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|handle| handle.0 as HWND)
}

/// Sets one 32-bit DWM window attribute. Older Windows versions ignore attributes they do not
/// know, which is fine.
fn set_attribute(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE, value: u32) {
    // SAFETY: hwnd is our live window; the pointer and size describe a valid u32 for the call.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute as u32,
            std::ptr::from_ref(&value).cast(),
            std::mem::size_of_val(&value) as u32,
        );
    }
}

/// Asks DWM for antialiased rounded corners; undecorated windows are square by default.
pub fn round_corners(window: &WebviewWindow) {
    let Some(hwnd) = hwnd(window) else { return };
    set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32);
}

/// Hides DWM's frame (corners and border, see [`NO_FRAME`]), so a transparent window shows only
/// what its page draws.
pub fn hide_frame(window: &WebviewWindow) {
    let Some(hwnd) = hwnd(window) else { return };
    for (attribute, value) in NO_FRAME {
        set_attribute(hwnd, attribute, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_frame_has_square_corners_and_no_border() {
        // Measured on build 26300 (2026-12-04): DWM's rounding or border would draw an edge
        // around the transparent window rectangle.
        let corner_do_not_round = 1;
        let border_color_none = 0xFFFF_FFFE;
        assert_eq!(
            NO_FRAME,
            [
                (DWMWA_WINDOW_CORNER_PREFERENCE, corner_do_not_round),
                (DWMWA_BORDER_COLOR, border_color_none),
            ]
        );
    }
}
