//! Native window chrome that Tauri does not expose: Windows 11 rounded corners and the live,
//! blurred desktop behind the settings window (the accent-policy acrylic), and a frameless
//! dictation bar (no DWM corners or border around its capsule region).

use std::ffi::c_void;

use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWINDOWATTRIBUTE,
};

/// Tint of the settings window's acrylic: 0x0C (5 %) over a neutral grey (rgb 0x70).
/// Measured on build 26300 (2026-12-04): the lightness follows the tint colour, not its alpha. A
/// dark tint renders near black over a light wallpaper at any alpha from 0x06 to 0x30; this grey
/// shows the blurred desktop as light as prototype A. Alpha 0x06 renders fine, 0x01 renders black.
pub const SETTINGS_TINT: u32 = abgr(0x70, 0x70, 0x70, 0x0C);
/// The lowest tint alpha seen to render correctly (0x01 renders solid black).
const MIN_TINT_ALPHA: u32 = 0x06;
// Checked at compile time: the settings tint never drops to a near-clear alpha (black).
const _: () = assert!(SETTINGS_TINT >> 24 >= MIN_TINT_ALPHA);

/// What the dictation bar asks DWM for (attribute, 32-bit value), so nothing of the window frame
/// shows around its capsule region: square corners and no border. Measured on build 26300
/// (2026-12-04): with the accent off and these two, the region clips the window cleanly.
pub const NO_FRAME: [(DWMWINDOWATTRIBUTE, u32); 2] = [
    (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32),
    (DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE),
];

/// `WINDOWCOMPOSITIONATTRIB::WCA_ACCENT_POLICY`.
const WCA_ACCENT_POLICY: u32 = 19;
/// `ACCENT_STATE::ACCENT_ENABLE_ACRYLICBLURBEHIND`: the blur that stays on while inactive.
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
/// Accent flag 2: use `GradientColor` as the tint.
const ACCENT_FLAG_GRADIENT_COLOR: u32 = 2;

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

// Undocumented, exported by user32.dll since Windows 7 and not part of windows-sys.
#[link(name = "user32", kind = "raw-dylib")]
extern "system" {
    fn SetWindowCompositionAttribute(hwnd: HWND, data: *mut WindowCompositionAttribData) -> i32;
}

/// Packs a colour as the accent policy reads it: ABGR, alpha in the high byte, red in the low one.
pub const fn abgr(r: u8, g: u8, b: u8, alpha: u8) -> u32 {
    (alpha as u32) << 24 | (b as u32) << 16 | (g as u32) << 8 | r as u32
}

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

/// Hides DWM's frame (corners and border, see [`NO_FRAME`]), so a window clipped to a region shows
/// only that region.
pub fn hide_frame(window: &WebviewWindow) {
    let Some(hwnd) = hwnd(window) else { return };
    for (attribute, value) in NO_FRAME {
        set_attribute(hwnd, attribute, value);
    }
}

/// Shows the live desktop behind the window, blurred, with `tint` (ABGR, see [`abgr`]) on top.
/// Unlike Tauri's "blur" (black on build 26300) and the DWM system backdrop (grey while
/// inactive), the accent-policy acrylic stays live while the window is inactive. Windows that do
/// not know the attribute ignore it.
pub fn apply_acrylic(window: &WebviewWindow, tint: u32) {
    let Some(hwnd) = hwnd(window) else { return };
    let mut policy = AccentPolicy {
        accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
        accent_flags: ACCENT_FLAG_GRADIENT_COLOR,
        gradient_color: tint,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: std::ptr::from_mut(&mut policy).cast(),
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    // SAFETY: hwnd is our live window; data points to a policy that outlives the call, and
    // cb_data is its size.
    unsafe {
        SetWindowCompositionAttribute(hwnd, &mut data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abgr_puts_alpha_high_then_blue_green_red() {
        assert_eq!(abgr(0x10, 0x10, 0x10, 0x30), 0x3010_1010);
        assert_eq!(abgr(0x01, 0x02, 0x03, 0x04), 0x0403_0201);
        assert_eq!(abgr(16, 18, 24, 0x30), 0x3018_1210);
    }

    #[test]
    fn bar_frame_has_square_corners_and_no_border() {
        // Measured on build 26300 (2026-12-04): with these two the capsule region clips the bar
        // cleanly; DWM's rounding or border would draw an edge around the window rectangle.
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
