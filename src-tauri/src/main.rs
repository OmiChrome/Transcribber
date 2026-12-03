#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod auth;
mod autostart;
mod chrome;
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
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::session::Phase;
use crate::settings::Settings;

/// Command-line flag for testing: everything runs, but nothing is typed and Enter is never pressed.
const DRY_RUN_FLAG: &str = "--dry-run";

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

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<(), String> {
    settings.validate()?;
    let previous = lock(&state.settings).clone();
    let hotkey_changed = previous.hotkey != settings.hotkey;
    // Also retries an unchanged hotkey that is not registered at the moment.
    if hotkey_changed || !state.hotkey_ok.load(Ordering::SeqCst) {
        if let Err(message) = register_hotkey(&app, &settings.hotkey) {
            if hotkey_changed {
                let _ = register_hotkey(&app, &previous.hotkey);
            }
            return Err(message);
        }
    }
    if previous.autostart != settings.autostart {
        if let Err(message) = sync_autostart(settings.autostart) {
            if hotkey_changed {
                let _ = register_hotkey(&app, &previous.hotkey);
            }
            return Err(message);
        }
    }
    if let Err(err) = settings::save(&state.config_dir, &settings) {
        if hotkey_changed {
            let _ = register_hotkey(&app, &previous.hotkey);
        }
        if previous.autostart != settings.autostart {
            let _ = sync_autostart(previous.autostart);
        }
        return Err(format!(
            "Einstellungen konnten nicht gespeichert werden: {err}"
        ));
    }
    *lock(&state.settings) = settings;
    Ok(())
}

/// While the settings window records a new hotkey, the current one is released, so pressing it
/// is recorded instead of starting a dictation.
#[tauri::command]
fn set_hotkey_capture(app: AppHandle, capturing: bool) -> Result<(), String> {
    if capturing {
        let state = app.state::<AppState>();
        state.hotkey_ok.store(false, Ordering::SeqCst);
        app.global_shortcut()
            .unregister_all()
            .map_err(|err| err.to_string())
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

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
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

/// Shows a message in the settings window, now if it is open, otherwise when it opens.
fn notify_settings(app: &AppHandle, message: &str) {
    if app.get_webview_window("settings").is_some() {
        let _ = app.emit_to("settings", "settings://notice", message);
    } else {
        *lock(&app.state::<AppState>().notice) = Some(message.to_owned());
    }
    show_settings(app);
}

/// Replaces the registered toggle shortcut. Only one global shortcut is ever registered.
/// Keeps `AppState::hotkey_ok` in step with what is actually registered.
fn register_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let shortcuts = app.global_shortcut();
    let result = shortcuts
        .unregister_all()
        .map_err(|err| err.to_string())
        .and_then(|()| {
            shortcuts.register(hotkey).map_err(|err| {
                format!("Tastenkürzel „{hotkey}“ ist ungültig oder bereits belegt ({err})")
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

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(
        app,
        "toggle",
        "Aufnahme starten / stoppen",
        true,
        None::<&str>,
    )?;
    let open = MenuItem::with_id(app, "settings", "Einstellungen …", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Beenden", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &open, &separator, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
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
                notify_settings(app, "Transcribber läuft schon ohne --dry-run und tippt echt. Erst beenden, dann mit --dry-run starten.");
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
            take_notice,
            hotkey_status,
            quit_app
        ])
        .build(tauri::generate_context!())
        .expect("Transcribber failed to start")
        .run(|_app, event| {
            // Stay in the tray when the last visible window closes; only "Beenden" (exit code set) quits.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}
