//! Linux: the window manager draws (or leaves out) corners and borders; nothing to do.

use tauri::WebviewWindow;

pub fn round_corners(_window: &WebviewWindow) {}

#[allow(dead_code)]
pub fn hide_frame(_window: &WebviewWindow) {}
