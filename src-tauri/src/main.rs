#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod auth;
mod autostart;
mod chrome;
mod clipboard;
mod i18n;
mod inject;
mod overlay;
mod providers;
mod session;
mod settings;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    Wry,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::i18n::{text, Language};
use crate::session::Phase;
use crate::settings::Settings;

/// Command-line flag for testing: everything runs, but nothing is typed, Enter is never pressed and
/// the clipboard is never touched.
const DRY_RUN_FLAG: &str = "--dry-run";
/// Tells both windows the new string table after the app language changed.
const LANGUAGE_EVENT: &str = "app://language";
const TRAY_ID: &str = "main";

/// Shared application state, managed by Tauri.
pub struct AppState {
    pub settings: Mutex<Settings>,
    pub phase: Mutex<Phase>,
    pub config_dir: PathBuf,
    /// False when the configured hotkey is not registered (taken by another app, or the
    /// settings window is recording a new one).
    pub hotkey_ok: AtomicBool,
    pub dry_run: bool,
    /// A message for the settings window that it has not shown yet.
    pub notice: Mutex<Option<String>>,
}

/// Locks a mutex and keeps working with the data even if another thread panicked while holding it.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    lock(&state.settings).clone()
}

/// How a save goes on after the hotkey step. `registration` is the result of registering the
/// hotkey, or `None` when it was registered and unchanged (nothing to do). Returns whether the
/// hotkey is registered now, or the message that stops the whole save.
fn hotkey_outcome(changed: bool, registration: Option<Result<(), String>>) -> Result<bool, String> {
    match registration {
        None | Some(Ok(())) => Ok(true),
        // A new hotkey that cannot be registered is not saved.
        Some(Err(message)) if changed => Err(message),
        // The stored hotkey is held by another app: everything else is still saved.
        Some(Err(_)) => Ok(false),
    }
}

/// What a save reports besides success: whether the hotkey is registered now.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveReport {
    hotkey_ok: bool,
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<SaveReport, String> {
    settings.validate()?;
    let previous = lock(&state.settings).clone();
    let hotkey_changed = previous.hotkey != settings.hotkey;
    // Also retries an unchanged hotkey that is not registered at the moment.
    let registration = (hotkey_changed || !state.hotkey_ok.load(Ordering::SeqCst))
        .then(|| register_hotkey(&app, &settings.hotkey));
    let hotkey_ok = match hotkey_outcome(hotkey_changed, registration) {
        Ok(registered) => registered,
        Err(message) => {
            let _ = register_hotkey(&app, &previous.hotkey);
            return Err(message);
        }
    };
    if previous.autostart != settings.autostart {
        if let Err(message) = sync_autostart(settings.autostart) {
            if hotkey_changed {
                let _ = register_hotkey(&app, &previous.hotkey);
            }
            return Err(message);
        }
    }
    if let Err(err) = settings::save(&state.config_dir, &settings) {
        eprintln!("settings not saved: {err}");
        if hotkey_changed {
            let _ = register_hotkey(&app, &previous.hotkey);
        }
        if previous.autostart != settings.autostart {
            let _ = sync_autostart(previous.autostart);
        }
        return Err(text("settings.saveFailed"));
    }
    let language = settings.app_language;
    *lock(&state.settings) = settings;
    if previous.app_language != language {
        apply_language(&app, language);
    }
    Ok(SaveReport { hotkey_ok })
}

/// The string table of the current app language, for a window that has just opened.
#[tauri::command]
fn get_strings() -> i18n::Strings {
    i18n::Strings::current()
}

/// Switches every text to `language` without a restart: Rust messages from now on, the tray menu
/// now, and both windows through their listener.
fn apply_language(app: &AppHandle, language: Language) {
    i18n::set(language);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        match tray_menu(app) {
            Ok(menu) => {
                if let Err(err) = tray.set_menu(Some(menu)) {
                    eprintln!("tray menu not replaced: {err}");
                }
            }
            Err(err) => eprintln!("tray menu not built: {err}"),
        }
    }
    let _ = app.emit(LANGUAGE_EVENT, i18n::Strings::current());
}

/// While the settings window records a new hotkey, the current one is released, so pressing it
/// is recorded instead of starting a dictation.
#[tauri::command]
fn set_hotkey_capture(app: AppHandle, capturing: bool) -> Result<(), String> {
    if capturing {
        let state = app.state::<AppState>();
        state.hotkey_ok.store(false, Ordering::SeqCst);
        app.global_shortcut().unregister_all().map_err(|err| {
            eprintln!("hotkey not released: {err}");
            text("hotkey.releaseFailed")
        })
    } else {
        restore_hotkey(&app)
    }
}

#[tauri::command]
async fn list_microphones() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(audio::input_devices)
        .await
        .unwrap_or_default()
}

#[derive(Serialize)]
struct AuthOverview {
    claude: auth::RouteStatus,
    codex: auth::RouteStatus,
}

#[tauri::command]
fn auth_status() -> AuthOverview {
    AuthOverview {
        claude: auth::claude_status(),
        codex: auth::codex_status(),
    }
}

/// The message for the settings window, if one is waiting (shown once).
#[tauri::command]
fn take_notice(state: State<'_, AppState>) -> Option<String> {
    lock(&state.notice).take()
}

#[tauri::command]
fn hotkey_status(state: State<'_, AppState>) -> bool {
    state.hotkey_ok.load(Ordering::SeqCst)
}

/// Release builds keep the Run entry in step with the setting; debug builds never touch it, so a
/// development build cannot point Windows at `target\debug`.
fn sync_autostart(enabled: bool) -> Result<(), String> {
    if cfg!(debug_assertions) {
        Ok(())
    } else {
        autostart::apply(enabled)
    }
}

/// Shows a message in the settings window. The message is always stored and the event only wakes
/// the page, which takes it with `take_notice` (also when it starts), so a page that has not
/// registered its listener yet still shows it, and shows it once.
fn notify_settings(app: &AppHandle, message: &str) {
    *lock(&app.state::<AppState>().notice) = Some(message.to_owned());
    let _ = app.emit_to("settings", "settings://notice", ());
    show_settings(app);
}

/// Replaces the registered toggle shortcut. Only one global shortcut is ever registered.
/// Keeps `AppState::hotkey_ok` in step with what is actually registered.
fn register_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let shortcuts = app.global_shortcut();
    let result = shortcuts
        .unregister_all()
        .map_err(|err| {
            eprintln!("hotkey not released: {err}");
            text("hotkey.releaseFailed")
        })
        .and_then(|()| {
            shortcuts.register(hotkey).map_err(|err| {
                eprintln!("hotkey {hotkey} not registered: {err}");
                text("hotkey.unavailable")
            })
        });
    state.hotkey_ok.store(result.is_ok(), Ordering::SeqCst);
    result
}

/// Registers the saved hotkey again (after recording a new one was cancelled or the window closed).
fn restore_hotkey(app: &AppHandle) -> Result<(), String> {
    let hotkey = lock(&app.state::<AppState>().settings).hotkey.clone();
    register_hotkey(app, &hotkey)
}

/// Builds a window declared in tauri.conf.json (all are declared with "create": false).
fn build_window(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|config| config.label == label)
        .cloned()
        .ok_or(tauri::Error::WindowNotFound)?;
    WebviewWindowBuilder::from_config(app, &config)?.build()
}

/// The settings window only exists while it is open, so its WebView costs no memory in the tray.
fn show_settings(app: &AppHandle) {
    let window = match app.get_webview_window("settings") {
        Some(window) => window,
        None => match build_window(app, "settings") {
            Ok(window) => {
                // Opaque graphite page (tauri.conf.json backgroundColor), DWM's rounded corners.
                chrome::round_corners(&window);
                window
            }
            Err(err) => {
                eprintln!("settings window could not be created: {err}");
                return;
            }
        },
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// The tray menu in the current app language; rebuilt when the language changes.
fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let toggle = MenuItem::with_id(app, "toggle", text("tray.toggle"), true, None::<&str>)?;
    let open = MenuItem::with_id(app, "settings", text("tray.settings"), true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", text("app.quit"), true, None::<&str>)?;
    Menu::with_items(app, &[&toggle, &open, &separator, &quit])
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Transcribber")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => session::toggle(app),
            "settings" => show_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_settings(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn main() {
    let dry_run = std::env::args().any(|arg| arg == DRY_RUN_FLAG);
    tauri::Builder::default()
        // Must be the first plugin: a second start only opens the settings of the running app.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|arg| arg == DRY_RUN_FLAG) && !app.state::<AppState>().dry_run {
                // The flag cannot reach a running instance, which would really type.
                notify_settings(app, &text("app.alreadyRunning"));
            } else {
                show_settings(app);
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        session::toggle(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let config_dir = app.path().app_config_dir()?;
            let first_run = !settings::file_path(&config_dir).exists();
            let settings = settings::load(&config_dir);
            // Before anything builds a text: the tray menu below and every message after it.
            i18n::set(settings.app_language);
            let hotkey = settings.hotkey.clone();
            let autostart_enabled = settings.autostart;
            app.manage(AppState {
                settings: Mutex::new(settings),
                phase: Mutex::new(Phase::Idle),
                config_dir,
                hotkey_ok: AtomicBool::new(false),
                dry_run,
                notice: Mutex::new(None),
            });
            // Windows are built only after the state exists, so their first command calls cannot
            // reach unmanaged state. The overlay is created up front so it appears instantly.
            build_window(app.handle(), "overlay")?;
            build_tray(app.handle())?;
            overlay::prepare(app.handle());
            // Keeps the Run entry pointing at the executable that is running now.
            if let Err(message) = sync_autostart(autostart_enabled) {
                eprintln!("{message}");
            }
            let hotkey_ok = register_hotkey(app.handle(), &hotkey).is_ok();
            if first_run || !hotkey_ok {
                show_settings(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // The overlay lives as long as the app; the settings window really closes.
            WindowEvent::CloseRequested { api, .. } if window.label() == "overlay" => {
                api.prevent_close();
                let _ = window.hide();
            }
            // A move to a monitor with another scale resizes the window (WM_DPICHANGED): the
            // position follows the actual size.
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
                if window.label() == "overlay" =>
            {
                overlay::refit(window.app_handle());
            }
            // Closing the window while it records a hotkey must not leave the app without one.
            WindowEvent::Destroyed if window.label() == "settings" => {
                let app = window.app_handle();
                if !app.state::<AppState>().hotkey_ok.load(Ordering::SeqCst) {
                    let _ = restore_hotkey(app);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            set_hotkey_capture,
            list_microphones,
            auth_status,
            get_strings,
            take_notice,
            hotkey_status
        ])
        .build(tauri::generate_context!())
        .expect("Transcribber failed to start")
        .run(|_app, event| {
            // Stay in the tray when the last visible window closes; only "Quit" (exit code set) quits.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quitting_is_only_offered_in_the_tray_menu() {
        // 2026-12-04, the owner: quitting from the settings window happened too easily by
        // accident, so only the tray menu quits the app.
        let page = include_str!("../../ui/settings.html");
        let script = include_str!("../../ui/settings.js");
        assert!(
            !page.contains("app.quit"),
            "the settings window must not offer Quit"
        );
        assert!(
            !script.contains("quit_app"),
            "the settings page must not quit the app"
        );
    }

    /// A window entry of tauri.conf.json.
    fn window_config(label: &str) -> serde_json::Value {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap_or_default();
        config["app"]["windows"]
            .as_array()
            .and_then(|windows| windows.iter().find(|window| window["label"] == label))
            .cloned()
            .unwrap_or_else(|| panic!("tauri.conf.json has no {label} window"))
    }

    #[test]
    fn settings_window_is_opaque_graphite() {
        // 2026-12-05 (spec AC-01): no glass. The settings window paints its own opaque graphite,
        // so nothing of the desktop shows through it and no white flashes before the page loads.
        let settings = window_config("settings");
        assert_ne!(
            settings["transparent"],
            serde_json::Value::Bool(true),
            "the settings window must not be transparent"
        );
        let colour = settings["backgroundColor"].as_str().unwrap_or_default();
        let hex = colour.strip_prefix('#').filter(|hex| hex.len() == 6);
        let dark = hex.is_some_and(|hex| {
            (0..3).all(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).is_ok_and(|c| c < 0x30))
        });
        assert!(
            dark,
            "the settings window needs an opaque dark backgroundColor, got {colour:?}"
        );
    }

    #[test]
    fn a_new_hotkey_that_cannot_be_registered_stops_the_save() {
        assert_eq!(
            hotkey_outcome(true, Some(Err("taken".to_owned()))),
            Err("taken".to_owned())
        );
        assert_eq!(hotkey_outcome(true, Some(Ok(()))), Ok(true));
    }

    #[test]
    fn an_unchanged_hotkey_held_by_another_app_does_not_block_other_settings() {
        // The other fields are saved; the hotkey state is reported on its own.
        assert_eq!(
            hotkey_outcome(false, Some(Err("taken".to_owned()))),
            Ok(false)
        );
        assert_eq!(hotkey_outcome(false, Some(Ok(()))), Ok(true));
        assert_eq!(hotkey_outcome(false, None), Ok(true));
    }
}
