#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod auth;
#[cfg(windows)]
mod autostart;
#[cfg(not(windows))]
#[path = "autostart_linux.rs"]
mod autostart;
#[cfg(windows)]
mod chrome;
#[cfg(not(windows))]
#[path = "chrome_linux.rs"]
mod chrome;
mod clipboard;
mod diff;
mod i18n;
mod inject;
#[cfg(not(windows))]
mod inject_linux;
#[cfg(windows)]
mod overlay;
#[cfg(not(windows))]
#[path = "overlay_linux.rs"]
mod overlay;
mod providers;
mod recordings;
mod session;
mod settings;
mod tray;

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
use crate::settings::{Hotkey, Settings};

/// Command-line flag for testing: everything runs, but nothing is typed, Enter is never pressed,
/// the clipboard is never touched and no recording is written, deleted or repaired.
const DRY_RUN_FLAG: &str = "--dry-run";
/// Starts or stops a dictation in the running app (bind it to a key in the desktop's shortcut
/// settings; Wayland gives apps no global hotkeys).
const TOGGLE_FLAG: &str = "--toggle";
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
    /// The same for the second hotkey; true while none is set.
    pub second_hotkey_ok: AtomicBool,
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

/// What registering the shortcuts gave: the first one's result, and the second one's when a
/// second hotkey is set.
struct Registration {
    first: Result<(), String>,
    second: Option<Result<(), String>>,
}

impl Registration {
    fn report(&self) -> HotkeyReport {
        HotkeyReport {
            hotkey_ok: self.first.is_ok(),
            second_hotkey_ok: self.second.as_ref().is_none_or(Result::is_ok),
        }
    }
}

/// Whether each hotkey is registered now (a second hotkey that is not set counts as registered).
/// A save, `hotkey_status` and the end of a recording report it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct HotkeyReport {
    hotkey_ok: bool,
    second_hotkey_ok: bool,
}

/// Whether a save registers the shortcuts again: when either changed, and to retry one that is
/// not registered at the moment.
fn needs_registration(first_changed: bool, second_changed: bool, now: HotkeyReport) -> bool {
    first_changed || second_changed || !now.hotkey_ok || !now.second_hotkey_ok
}

/// How a save goes on after the hotkey step, for both keys (see `hotkey_outcome`).
/// `registration` is `None` when nothing had to be registered.
fn save_outcome(
    first_changed: bool,
    second_changed: bool,
    registration: Option<Registration>,
) -> Result<HotkeyReport, String> {
    let Some(registration) = registration else {
        return Ok(HotkeyReport {
            hotkey_ok: true,
            second_hotkey_ok: true,
        });
    };
    Ok(HotkeyReport {
        hotkey_ok: hotkey_outcome(first_changed, Some(registration.first))?,
        second_hotkey_ok: hotkey_outcome(second_changed, registration.second)?,
    })
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<HotkeyReport, String> {
    settings.validate()?;
    let previous = lock(&state.settings).clone();
    let first_changed = previous.hotkey != settings.hotkey;
    let second_changed = previous.second_hotkey != settings.second_hotkey;
    let hotkey_changed = first_changed || second_changed;
    let registration = needs_registration(first_changed, second_changed, hotkey_report(&state))
        .then(|| register_hotkeys(&app, &settings));
    let report = match save_outcome(first_changed, second_changed, registration) {
        Ok(report) => report,
        Err(message) => {
            register_hotkeys(&app, &previous);
            return Err(message);
        }
    };
    if previous.autostart != settings.autostart {
        if let Err(message) = sync_autostart(settings.autostart) {
            if hotkey_changed {
                register_hotkeys(&app, &previous);
            }
            return Err(message);
        }
    }
    // The window never sets or resets the risk notice; the stored state is read just before saving.
    let settings = settings.with_notice_of(&lock(&state.settings));
    if let Err(err) = settings::save(&state.config_dir, &settings) {
        eprintln!("settings not saved: {err}");
        if hotkey_changed {
            register_hotkeys(&app, &previous);
        }
        if previous.autostart != settings.autostart {
            let _ = sync_autostart(previous.autostart);
        }
        return Err(text("settings.saveFailed"));
    }
    let language = settings.app_language;
    let tray_icon = settings.show_tray_icon;
    *lock(&state.settings) = settings;
    if previous.app_language != language {
        apply_language(&app, language);
    }
    if previous.show_tray_icon != tray_icon {
        tray::set_shown(&app, tray_icon);
    }
    Ok(report)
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
    tray::refresh_text(app);
    let _ = app.emit(LANGUAGE_EVENT, i18n::Strings::current());
}

/// While the settings window records a new hotkey, both hotkeys are released, so pressing either
/// is recorded instead of starting a dictation. Ending the recording registers both again and
/// reports which are registered.
#[tauri::command]
fn set_hotkey_capture(app: AppHandle, capturing: bool) -> Result<HotkeyReport, String> {
    if capturing {
        let state = app.state::<AppState>();
        state.hotkey_ok.store(false, Ordering::SeqCst);
        state.second_hotkey_ok.store(false, Ordering::SeqCst);
        app.global_shortcut().unregister_all().map_err(|err| {
            eprintln!("hotkeys not released: {err}");
            text("hotkey.releaseFailed")
        })?;
        Ok(hotkey_report(&state))
    } else {
        Ok(restore_hotkeys(&app))
    }
}

#[tauri::command]
async fn list_microphones() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(audio::input_devices)
        .await
        .unwrap_or_default()
}

/// Opens the folder of the kept dictations in Explorer, creating it if it is missing. The error is
/// the message for the status line, with the next step.
#[tauri::command]
async fn open_recordings_folder(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || recordings::open_folder(&app))
        .await
        .unwrap_or_else(|err| {
            eprintln!("recordings folder task failed: {err}");
            Err(text("error.unexpected"))
        })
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

/// Whether the risk notice still has to be accepted (spec 2026-12-13c, D4, D5); while it does, the
/// settings window shows it over the card.
#[tauri::command]
fn risk_notice_pending(state: State<'_, AppState>) -> bool {
    !lock(&state.settings).has_accepted_notice()
}

/// "I understand, continue" in the risk notice: stored at once, so every dictation request from now
/// on starts a dictation, without a restart (D6). The lock is held across the save, so no other
/// change of the settings can come in between.
#[tauri::command]
fn accept_risk_notice(state: State<'_, AppState>) -> Result<(), String> {
    let mut settings = lock(&state.settings);
    match settings::accept_notice(&state.config_dir, &settings) {
        Ok(accepted) => {
            *settings = accepted;
            Ok(())
        }
        Err(err) => {
            eprintln!("risk notice acceptance not saved: {err}");
            Err(text("settings.saveFailed"))
        }
    }
}

/// Whether "Quit Transcribber" in the risk notice quits the app: only while the notice is not
/// accepted, so the settings window still cannot quit the app otherwise (owner, 2026-12-04).
fn notice_quits(settings: &Settings) -> bool {
    !settings.has_accepted_notice()
}

/// "Quit Transcribber" in the risk notice: the app exits as with the tray menu's Quit (D6).
#[tauri::command]
fn decline_risk_notice(app: AppHandle, state: State<'_, AppState>) {
    if notice_quits(&lock(&state.settings)) {
        app.exit(0);
    }
}

#[tauri::command]
fn hotkey_status(state: State<'_, AppState>) -> HotkeyReport {
    hotkey_report(&state)
}

fn hotkey_report(state: &AppState) -> HotkeyReport {
    HotkeyReport {
        hotkey_ok: state.hotkey_ok.load(Ordering::SeqCst),
        second_hotkey_ok: state.second_hotkey_ok.load(Ordering::SeqCst),
    }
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

/// Replaces the registered toggle shortcuts with those of `settings`: the first hotkey, and the
/// second one when it is set. Keeps `AppState::hotkey_ok` and `second_hotkey_ok` in step with
/// what is actually registered.
fn register_hotkeys(app: &AppHandle, settings: &Settings) -> Registration {
    let state = app.state::<AppState>();
    let shortcuts = app.global_shortcut();
    let released = shortcuts.unregister_all().map_err(|err| {
        eprintln!("hotkeys not released: {err}");
        text("hotkey.releaseFailed")
    });
    let mut registration = Registration {
        first: Err(text("hotkey.unavailable")),
        second: None,
    };
    for (key, hotkey) in settings.shortcuts() {
        let result = released.clone().and_then(|()| {
            shortcuts.register(hotkey).map_err(|err| {
                eprintln!("hotkey {hotkey} not registered: {err}");
                text("hotkey.unavailable")
            })
        });
        match key {
            Hotkey::First => registration.first = result,
            Hotkey::Second => registration.second = Some(result),
        }
    }
    let report = registration.report();
    state.hotkey_ok.store(report.hotkey_ok, Ordering::SeqCst);
    state
        .second_hotkey_ok
        .store(report.second_hotkey_ok, Ordering::SeqCst);
    registration
}

/// Registers the saved hotkeys again (after recording a new one ended or the window closed).
fn restore_hotkeys(app: &AppHandle) -> HotkeyReport {
    let settings = lock(&app.state::<AppState>().settings).clone();
    register_hotkeys(app, &settings).report()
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

/// Under Wayland, run the windows through XWayland so the overlay can stay on top and be placed,
/// and turn off WebKit's DMA-BUF renderer, which shows blank windows on some GPUs. Portable: every
/// file the app, GTK or WebKit writes goes to `transcribber-data/` next to the executable.
#[cfg(target_os = "linux")]
fn linux_env() {
    for (key, value) in [
        ("GDK_BACKEND", "x11"),
        ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
    ] {
        if std::env::var_os(key).is_none() {
            std::env::set_var(key, value);
        }
    }
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("transcribber-data")))
    else {
        return;
    };
    for (key, sub) in [
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_STATE_HOME", "state"),
    ] {
        let path = dir.join(sub);
        let _ = std::fs::create_dir_all(&path);
        std::env::set_var(key, path);
    }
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
    let (icon, tooltip) = tray::first_look(app);
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            // The tray menu starts with the first key's microphone.
            "toggle" => session::toggle(app, Hotkey::First),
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
    if let Some(icon) = icon {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn main() {
    #[cfg(target_os = "linux")]
    linux_env();
    let dry_run = std::env::args().any(|arg| arg == DRY_RUN_FLAG);
    tauri::Builder::default()
        // Must be the first plugin: a second start only opens the settings of the running app.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|arg| arg == TOGGLE_FLAG) {
                session::toggle(app, Hotkey::First);
            } else if args.iter().any(|arg| arg == DRY_RUN_FLAG) && !app.state::<AppState>().dry_run
            {
                // The flag cannot reach a running instance, which would really type.
                notify_settings(app, &text("app.alreadyRunning"));
            } else {
                show_settings(app);
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        // Each shortcut starts with its own microphone; either one stops.
                        let key = lock(&app.state::<AppState>().settings).hotkey_of(shortcut);
                        session::toggle(app, key);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let config_dir = app.path().app_config_dir()?;
            let first_run = !settings::file_path(&config_dir).exists();
            let settings = settings::load(&config_dir);
            // Until the risk notice is accepted, every start opens the settings window with it
            // (spec 2026-12-13c, D4), also a start from autostart.
            let notice_pending = !settings.has_accepted_notice();
            // Before anything builds a text: the tray menu below and every message after it.
            i18n::set(settings.app_language);
            let saved = settings.clone();
            let autostart_enabled = settings.autostart;
            app.manage(AppState {
                settings: Mutex::new(settings),
                phase: Mutex::new(Phase::Idle),
                config_dir,
                hotkey_ok: AtomicBool::new(false),
                second_hotkey_ok: AtomicBool::new(true),
                dry_run,
                notice: Mutex::new(None),
            });
            // Windows are built only after the state exists, so their first command calls cannot
            // reach unmanaged state. The overlay is created up front so it appears instantly.
            build_window(app.handle(), "overlay")?;
            build_tray(app.handle())?;
            tray::set_shown(app.handle(), saved.show_tray_icon);
            overlay::prepare(app.handle());
            // Before any dictation can start, so its file is never mistaken for an unfinished one.
            // A second start never gets here: the single-instance plugin ends it first.
            recordings::repair_at_start(app.handle(), dry_run);
            // Keeps the Run entry pointing at the executable that is running now.
            if let Err(message) = sync_autostart(autostart_enabled) {
                eprintln!("{message}");
            }
            let report = register_hotkeys(app.handle(), &saved).report();
            if first_run || notice_pending || !report.hotkey_ok || !report.second_hotkey_ok {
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
                let report = hotkey_report(&app.state::<AppState>());
                if !report.hotkey_ok || !report.second_hotkey_ok {
                    restore_hotkeys(app);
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
            hotkey_status,
            open_recordings_folder,
            risk_notice_pending,
            accept_risk_notice,
            decline_risk_notice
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
        // accident, so only the tray menu quits the app. The one exception is the risk notice's
        // "Quit Transcribber" (spec 2026-12-13c, D5, D6), and it quits only while the notice is
        // not accepted (the_notice_quits_the_app_only_while_it_is_not_accepted).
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

    #[test]
    fn the_notice_quits_the_app_only_while_it_is_not_accepted() {
        assert!(
            notice_quits(&Settings::default()),
            "Quit in the notice must quit while the notice is not accepted"
        );
        let accepted = Settings {
            notice_accepted: settings::NOTICE_VERSION,
            ..Settings::default()
        };
        assert!(
            !notice_quits(&accepted),
            "once the notice is accepted the settings window must not quit the app"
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

    // Part A (2026-12-05): two shortcuts. No real global shortcut is registered here; the tests
    // cover the decisions around registering.

    fn report(hotkey_ok: bool, second_hotkey_ok: bool) -> HotkeyReport {
        HotkeyReport {
            hotkey_ok,
            second_hotkey_ok,
        }
    }

    fn registered(
        first: Result<(), &str>,
        second: Option<Result<(), &str>>,
    ) -> Option<Registration> {
        Some(Registration {
            first: first.map_err(str::to_owned),
            second: second.map(|result| result.map_err(str::to_owned)),
        })
    }

    #[test]
    fn a_new_second_key_that_cannot_be_registered_stops_the_save() {
        assert_eq!(
            save_outcome(false, true, registered(Ok(()), Some(Err("taken")))),
            Err("taken".to_owned()),
            "a second key another app holds must not be saved"
        );
        assert_eq!(
            save_outcome(false, true, registered(Ok(()), Some(Ok(())))),
            Ok(report(true, true))
        );
    }

    #[test]
    fn an_unchanged_second_key_held_by_another_app_does_not_block_other_settings() {
        assert_eq!(
            save_outcome(false, false, registered(Ok(()), Some(Err("taken")))),
            Ok(report(true, false)),
            "the other fields are saved and the second key is reported as not registered"
        );
    }

    #[test]
    fn a_removed_second_key_is_reported_as_fine() {
        // Removing it registers only the first key; there is no second result.
        assert_eq!(
            save_outcome(false, true, registered(Ok(()), None)),
            Ok(report(true, true))
        );
        assert_eq!(
            registered(Ok(()), None).map(|r| r.report()),
            Some(report(true, true))
        );
    }

    #[test]
    fn a_new_first_key_that_cannot_be_registered_still_stops_the_save() {
        assert_eq!(
            save_outcome(true, false, registered(Err("taken"), Some(Ok(())))),
            Err("taken".to_owned())
        );
        assert_eq!(save_outcome(false, false, None), Ok(report(true, true)));
    }

    #[test]
    fn changing_or_removing_the_second_key_registers_again() {
        let fine = report(true, true);
        assert!(
            needs_registration(false, true, fine),
            "second key changed or removed"
        );
        assert!(needs_registration(true, false, fine), "first key changed");
        assert!(
            needs_registration(false, false, report(true, false)),
            "an unchanged second key that is not registered is tried again"
        );
        assert!(needs_registration(false, false, report(false, true)));
        assert!(!needs_registration(false, false, fine), "nothing to do");
    }

    #[test]
    fn the_registration_report_names_each_key() {
        let both = registered(Ok(()), Some(Err("taken"))).map(|r| r.report());
        assert_eq!(both, Some(report(true, false)));
        let first = registered(Err("taken"), Some(Ok(()))).map(|r| r.report());
        assert_eq!(first, Some(report(false, true)));
    }

    #[test]
    fn recording_a_hotkey_releases_both_and_the_settings_page_waits_for_the_report() {
        // set_hotkey_capture(true) releases every shortcut (unregister_all) and marks both as not
        // registered; ending it registers both again. The page shows the report for each key.
        let source = include_str!("main.rs");
        let capture = source
            .split("fn set_hotkey_capture")
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .unwrap_or_default();
        assert!(
            capture.contains("unregister_all"),
            "capture must release every shortcut"
        );
        assert!(
            capture.contains("second_hotkey_ok.store(false"),
            "the second key must be marked released"
        );
        assert!(
            capture.contains("restore_hotkeys"),
            "ending the recording must register both again"
        );
        let script = include_str!("../../ui/settings.js");
        assert!(
            script.contains("showHotkeyState(report)"),
            "the settings page must show the report of both keys after a recording"
        );
    }
}
