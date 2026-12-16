//! Linux version of the overlay pill: a plain always-on-top, click-through window shown at the
//! bottom centre of the screen. Wayland may ignore the position; launch with GDK_BACKEND=x11
//! (main.rs does) to keep it where it belongs.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};

use crate::settings::Provider;

static SHOWN: AtomicBool = AtomicBool::new(false);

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


pub fn prepare(app: &AppHandle) {
    // Click-through is set in `show`: GTK cannot set it on a window that was never shown.
    if let Some(window) = window(app) {
        let _ = window.set_always_on_top(true);
        let _ = window.set_focusable(false);
    }
}

fn position(window: &WebviewWindow) {
    let _ = window.set_size(LogicalSize::new(WIDTH, HEIGHT));
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return;
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    let area = monitor.size();
    let origin = monitor.position();
    let x = origin.x + (area.width as i32 - size.width as i32) / 2;
    let y = origin.y + area.height as i32 - size.height as i32 - 40;
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

pub fn refit(_app: &AppHandle) {}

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

pub fn show(app: &AppHandle) {
    SHOWN.store(true, Ordering::SeqCst);
    on_main_thread(app, |window| {
        position(window);
        let _ = window.show();
        let _ = window.set_always_on_top(true);
        let _ = window.set_ignore_cursor_events(true);
    });
    let _ = app.emit_to(LABEL, "overlay://visible", true);
}

pub fn is_shown() -> bool {
    SHOWN.load(Ordering::SeqCst)
}

pub fn hide(app: &AppHandle) {
    SHOWN.store(false, Ordering::SeqCst);
    on_main_thread(app, |window| {
        if !SHOWN.load(Ordering::SeqCst) {
            let _ = window.hide();
        }
    });
    let _ = app.emit_to(LABEL, "overlay://visible", false);
}

pub fn emit(app: &AppHandle, view: View) {
    let _ = app.emit_to(LABEL, "overlay://state", view);
}

pub fn emit_level(app: &AppHandle, level: f32) {
    let _ = app.emit_to(LABEL, "overlay://level", level);
}
