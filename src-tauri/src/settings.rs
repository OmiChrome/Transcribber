//! User settings, stored as JSON in the app config directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use tauri_plugin_global_shortcut::Shortcut;

use crate::i18n::{self, Language};

/// Dictation languages offered in the UI. Claude needs a language code; Codex detects the language
/// itself.
pub const LANGUAGES: &[&str] = &["de", "en", "fr", "es", "it", "nl", "pl", "pt", "tr"];

/// The choices of "Keep recordings": how many of the newest dictations stay; 0 is Off.
pub const KEEP_RECORDINGS: [u32; 5] = [0, 1, 5, 10, 20];
/// Used when the file has no value, or one that is not a choice.
pub const DEFAULT_KEEP_RECORDINGS: u32 = 5;
/// What a file written by the first build of the option (an on/off switch that kept the newest 20)
/// means by `true`.
const KEEP_RECORDINGS_WHEN_ON: u32 = 20;

/// Version of the risk notice the user has to accept once before the first dictation (spec
/// 2026-12-13c, D3). A stored `noticeAccepted` below it counts as not accepted, so raising it shows
/// a changed notice again.
pub const NOTICE_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Codex,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Codex => "Codex",
        }
    }
}

/// How live typing works on the Claude route.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveMode {
    /// Words are typed as they are recognised; a sentence is corrected once its final arrives.
    #[default]
    Words,
    /// Each sentence is typed once, in one piece, when its final arrives.
    Sentences,
}

/// A missing, unknown or malformed value falls back to `Words` instead of making the whole
/// settings file unreadable.
impl<'de> Deserialize<'de> for LiveMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Ok(match value.as_str() {
            Some("sentences") => LiveMode::Sentences,
            _ => LiveMode::Words,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub provider: Provider,
    /// Exact device name; `None` uses the Windows default input device.
    pub microphone: Option<String>,
    /// Toggle shortcut in global-hotkey syntax, e.g. "Ctrl+Shift+Space".
    pub hotkey: String,
    /// Optional second toggle shortcut in the same syntax; empty means not set (the default). It
    /// starts the same dictation, recorded from `second_microphone`.
    pub second_hotkey: String,
    /// Exact device name for dictations started with the second shortcut; `None` uses the Windows
    /// default input device.
    pub second_microphone: Option<String>,
    /// Dictation language (sent to Claude Code), not the language of the app.
    pub language: String,
    /// Language of the interface and of every message. Missing in files written before it existed;
    /// those get the Windows display language.
    pub app_language: Language,
    /// Type each final sentence while recording instead of everything on stop.
    pub live_typing: bool,
    /// How live typing works on the Claude route; Codex always types whole finals.
    pub live_mode: LiveMode,
    /// Press Enter after the last text has been typed.
    pub press_enter: bool,
    /// Put the whole text of a dictation into the clipboard once, after typing and Enter. Typing
    /// itself never uses the clipboard.
    pub copy_to_clipboard: bool,
    /// How many of the newest dictations keep their audio and recognised text in the recordings
    /// folder (see `recordings`); 0 is Off, and the app then stores nothing of a dictation. One of
    /// `KEEP_RECORDINGS`; see `keep_recordings` for what loads from the file.
    #[serde(deserialize_with = "keep_recordings")]
    pub keep_recordings: u32,
    /// Start with Windows (Run entry in the registry).
    pub autostart: bool,
    /// Show the pill at the bottom of the screen during a dictation. Off, it still comes up for a
    /// view the user has to see: an error or a notice.
    pub show_pill: bool,
    /// Show the tray icon. Off, starting Transcribber again opens the settings.
    pub show_tray_icon: bool,
    /// The version of the risk notice the user accepted; 0 is none (see `NOTICE_VERSION`). Only
    /// `accept_notice` writes it; a save from the settings window keeps the stored value
    /// (`with_notice_of`).
    #[serde(deserialize_with = "notice_accepted")]
    pub notice_accepted: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: Provider::Claude,
            microphone: None,
            hotkey: "Ctrl+Shift+Space".to_owned(),
            second_hotkey: String::new(),
            second_microphone: None,
            language: "de".to_owned(),
            app_language: Language::system(),
            live_typing: true,
            live_mode: LiveMode::Words,
            press_enter: false,
            copy_to_clipboard: false,
            keep_recordings: DEFAULT_KEEP_RECORDINGS,
            autostart: true,
            show_pill: true,
            show_tray_icon: true,
            notice_accepted: 0,
        }
    }
}

/// A choice loads as it is; `true` and `false`, written by the first build of the option, load as 20
/// and Off; anything else (another number, a string, null) loads as the default instead of making
/// the whole settings file unreadable.
fn keep_recordings<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = Value::deserialize(deserializer)?;
    let keep = match value {
        Value::Bool(true) => Some(KEEP_RECORDINGS_WHEN_ON),
        Value::Bool(false) => Some(0),
        other => other
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .filter(|number| KEEP_RECORDINGS.contains(number)),
    };
    Ok(keep.unwrap_or(DEFAULT_KEEP_RECORDINGS))
}

/// An unsigned number loads as it is; anything else (a string, a negative or fractional number, a
/// number too large, null) loads as 0, not accepted, instead of making the whole settings file
/// unreadable.
fn notice_accepted<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .unwrap_or(0))
}

/// Which of the two global shortcuts was pressed. Only the microphone differs between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hotkey {
    First,
    Second,
}

impl Settings {
    /// Whether the user accepted the current risk notice; until then no dictation starts.
    pub fn has_accepted_notice(&self) -> bool {
        self.notice_accepted >= NOTICE_VERSION
    }

    /// The settings the window sent, with the notice state of `stored`: saving from the window
    /// never sets or resets it.
    pub fn with_notice_of(self, stored: &Settings) -> Settings {
        Settings {
            notice_accepted: stored.notice_accepted,
            ..self
        }
    }

    /// The shortcuts to register: the first one always, the second one when it is set.
    pub fn shortcuts(&self) -> Vec<(Hotkey, &str)> {
        let mut shortcuts = vec![(Hotkey::First, self.hotkey.as_str())];
        if let Some(second) = self.second_shortcut() {
            shortcuts.push((Hotkey::Second, second));
        }
        shortcuts
    }

    /// The second shortcut, if one is set.
    fn second_shortcut(&self) -> Option<&str> {
        Some(self.second_hotkey.trim()).filter(|hotkey| !hotkey.is_empty())
    }

    /// Which key a pressed shortcut belongs to: the second one if it is that shortcut, otherwise
    /// the first one, so the first key works as before.
    pub fn hotkey_of(&self, pressed: &Shortcut) -> Hotkey {
        let second = self
            .second_shortcut()
            .and_then(|hotkey| hotkey.parse::<Shortcut>().ok());
        if second.as_ref() == Some(pressed) {
            Hotkey::Second
        } else {
            Hotkey::First
        }
    }

    /// The microphone a dictation started with `key` records from (`None`: Windows default).
    pub fn microphone_for(&self, key: Hotkey) -> Option<&str> {
        match key {
            Hotkey::First => self.microphone.as_deref(),
            Hotkey::Second => self.second_microphone.as_deref(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !LANGUAGES.contains(&self.language.as_str()) {
            return Err(i18n::text_with(
                "dictationLanguage.unknown",
                &[("code", &self.language)],
            ));
        }
        if self.hotkey.trim().is_empty() {
            return Err(i18n::text("hotkey.missing"));
        }
        // Any key alone or with modifiers is allowed (owner decision 2026-12-03); it only has to
        // be a key Windows can register.
        if self.hotkey.parse::<Shortcut>().is_err() {
            return Err(i18n::text_with(
                "hotkey.unsupported",
                &[("hotkey", &self.hotkey)],
            ));
        }
        check_enter(&self.hotkey, self.press_enter)?;
        if let Some(second) = self.second_shortcut() {
            let parsed = second
                .parse::<Shortcut>()
                .map_err(|_| i18n::text_with("hotkey.unsupported", &[("hotkey", second)]))?;
            check_enter(second, self.press_enter)?;
            // Equal as the parser sees them, so case and spacing do not matter.
            if self.hotkey.parse::<Shortcut>().ok() == Some(parsed) {
                return Err(i18n::text("secondKey.sameAsFirst"));
            }
        }
        Ok(())
    }
}

/// The Enter we send after the text would trigger our own hotkey instead of the target.
fn check_enter(hotkey: &str, press_enter: bool) -> Result<(), String> {
    let bare_enter = ["enter", "numpadenter"].contains(&hotkey.trim().to_lowercase().as_str());
    if press_enter && bare_enter {
        return Err(i18n::text_with(
            "hotkey.enterConflict",
            &[("option", &i18n::text("typing.pressEnter"))],
        ));
    }
    Ok(())
}

pub fn file_path(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

/// Loads the settings; a missing or unreadable file yields the defaults, invalid fields are reset.
pub fn load(dir: &Path) -> Settings {
    let mut settings = fs::read_to_string(file_path(dir))
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default();
    let defaults = Settings::default();
    if !LANGUAGES.contains(&settings.language.as_str()) {
        settings.language = defaults.language;
    }
    if settings.hotkey.trim().is_empty() {
        settings.hotkey = defaults.hotkey;
    }
    settings
}

/// Stores that the user accepted the current risk notice and returns the settings as saved. Nothing
/// else changes; on an error nothing counts as accepted.
pub fn accept_notice(dir: &Path, current: &Settings) -> io::Result<Settings> {
    let accepted = Settings {
        notice_accepted: NOTICE_VERSION,
        ..current.clone()
    };
    save(dir, &accepted)?;
    Ok(accepted)
}

/// Writes atomically: temp file first, then rename over the old file.
pub fn save(dir: &Path, settings: &Settings) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let json = serde_json::to_vec_pretty(settings).map_err(io::Error::other)?;
    let tmp = dir.join("settings.json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(tmp, file_path(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("transcribber-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn defaults_are_valid() {
        assert!(Settings::default().validate().is_ok());
    }

    #[test]
    fn hotkeys_from_the_settings_window_are_accepted() {
        let hotkeys = [
            "Ctrl+Shift+Space",
            "Pause",
            "F24",
            "KeyA",
            "Shift+KeyK",
            "ScrollLock",
            "Ctrl+Alt+Super+Digit1",
        ];
        for hotkey in hotkeys {
            let settings = Settings {
                hotkey: hotkey.to_owned(),
                ..Settings::default()
            };
            assert!(settings.validate().is_ok(), "{hotkey}");
        }
    }

    #[test]
    fn enter_cannot_be_the_hotkey_while_enter_is_pressed_after_sending() {
        let with = |hotkey: &str, press_enter: bool| Settings {
            hotkey: hotkey.to_owned(),
            press_enter,
            ..Settings::default()
        };
        assert!(with("Enter", true).validate().is_err());
        assert!(with("NumpadEnter", true).validate().is_err());
        assert!(with("Ctrl+Enter", true).validate().is_ok());
        assert!(with("Enter", false).validate().is_ok());
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let settings = Settings {
            hotkey: "Ctrl+Nonsense".to_owned(),
            ..Settings::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let parsed: Settings = serde_json::from_str(r#"{"provider":"codex"}"#).unwrap();
        assert_eq!(parsed.provider, Provider::Codex);
        assert_eq!(parsed.hotkey, Settings::default().hotkey);
        assert!(parsed.live_typing);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = temp_dir("roundtrip");
        let settings = Settings {
            provider: Provider::Codex,
            microphone: Some("Mikrofon (USB)".to_owned()),
            hotkey: "Ctrl+Alt+KeyD".to_owned(),
            second_hotkey: String::new(),
            second_microphone: None,
            language: "en".to_owned(),
            app_language: Language::De,
            live_typing: false,
            live_mode: LiveMode::Words,
            press_enter: true,
            copy_to_clipboard: true,
            keep_recordings: 10,
            autostart: false,
            show_pill: true,
            show_tray_icon: true,
            notice_accepted: 0,
        };
        save(&dir, &settings).unwrap();
        assert_eq!(load(&dir), settings);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_language_is_rejected_and_reset_on_load() {
        let settings = Settings {
            language: "xx&evil=1".to_owned(),
            ..Settings::default()
        };
        assert!(settings.validate().is_err());
        let dir = temp_dir("badlang");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            file_path(&dir),
            r#"{"language":"xx&evil=1","provider":"codex"}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.language, "de");
        assert_eq!(loaded.provider, Provider::Codex);
        let _ = fs::remove_dir_all(&dir);
    }
    /// A file written before the app language existed keeps every value and gets the system
    /// language.
    #[test]
    fn file_without_app_language_keeps_its_values() {
        let dir = temp_dir("noapplang");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            file_path(&dir),
            r#"{"provider":"codex","microphone":"Mikrofon (USB)","hotkey":"Pause","language":"en","liveTyping":false,"pressEnter":true,"autostart":false}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(
            loaded,
            Settings {
                provider: Provider::Codex,
                microphone: Some("Mikrofon (USB)".to_owned()),
                hotkey: "Pause".to_owned(),
                second_hotkey: String::new(),
                second_microphone: None,
                language: "en".to_owned(),
                app_language: Language::system(),
                live_typing: false,
                live_mode: LiveMode::Words,
                press_enter: true,
                copy_to_clipboard: false,
                keep_recordings: DEFAULT_KEEP_RECORDINGS,
                autostart: false,
                show_pill: true,
                show_tray_icon: true,
                notice_accepted: 0,
            }
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_file_gives_the_system_language() {
        let dir = temp_dir("nofile");
        assert_eq!(load(&dir).app_language, Language::system());
    }

    #[test]
    fn app_language_is_stored_and_a_bad_value_keeps_the_rest() {
        let dir = temp_dir("applang");
        let settings = Settings {
            app_language: Language::De,
            ..Settings::default()
        };
        save(&dir, &settings).unwrap();
        let text = fs::read_to_string(file_path(&dir)).unwrap();
        assert!(text.contains(r#""appLanguage": "de""#), "{text}");
        fs::write(
            file_path(&dir),
            r#"{"appLanguage":"xx","provider":"codex","hotkey":"F9"}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.app_language, Language::system());
        assert_eq!(loaded.provider, Provider::Codex);
        assert_eq!(loaded.hotkey, "F9");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A file written before the clipboard option existed keeps every value and has it off.
    #[test]
    fn file_without_copy_to_clipboard_keeps_its_values_and_has_it_off() {
        let dir = temp_dir("nocopy");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            file_path(&dir),
            r#"{"provider":"codex","microphone":"Mikrofon (USB)","hotkey":"Pause","language":"en","appLanguage":"de","liveTyping":false,"pressEnter":true,"autostart":false}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert!(
            !loaded.copy_to_clipboard,
            "copy to clipboard must be off when the file does not have it"
        );
        assert_eq!(
            loaded,
            Settings {
                provider: Provider::Codex,
                microphone: Some("Mikrofon (USB)".to_owned()),
                hotkey: "Pause".to_owned(),
                second_hotkey: String::new(),
                second_microphone: None,
                language: "en".to_owned(),
                app_language: Language::De,
                live_typing: false,
                live_mode: LiveMode::Words,
                press_enter: true,
                copy_to_clipboard: false,
                keep_recordings: DEFAULT_KEEP_RECORDINGS,
                autostart: false,
                show_pill: true,
                show_tray_icon: true,
                notice_accepted: 0,
            }
        );
        assert!(
            !Settings::default().copy_to_clipboard,
            "the default must be off"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_to_clipboard_is_stored_in_camel_case_and_survives_save_and_load() {
        let dir = temp_dir("copy");
        let settings = Settings {
            copy_to_clipboard: true,
            ..Settings::default()
        };
        save(&dir, &settings).unwrap();
        let text = fs::read_to_string(file_path(&dir)).unwrap();
        assert!(text.contains(r#""copyToClipboard": true"#), "{text}");
        assert!(load(&dir).copy_to_clipboard, "the stored value was lost");
        let _ = fs::remove_dir_all(&dir);
    }

    // Part A (2026-12-05): the optional second hotkey with its own microphone.

    fn second(hotkey: &str) -> Settings {
        Settings {
            second_hotkey: hotkey.to_owned(),
            ..Settings::default()
        }
    }

    /// A file written before the second key existed keeps every value and has no second key.
    #[test]
    fn file_without_second_key_keeps_its_values_and_has_none() {
        let dir = temp_dir("nosecond");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            file_path(&dir),
            r#"{"provider":"codex","microphone":"Mikrofon (USB)","hotkey":"Pause","language":"en","appLanguage":"de","liveTyping":false,"pressEnter":true,"copyToClipboard":true,"autostart":false}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.second_hotkey, "", "the second key must not be set");
        assert_eq!(
            loaded.second_microphone, None,
            "the second microphone must be the default"
        );
        assert_eq!(
            loaded,
            Settings {
                provider: Provider::Codex,
                microphone: Some("Mikrofon (USB)".to_owned()),
                hotkey: "Pause".to_owned(),
                second_hotkey: String::new(),
                second_microphone: None,
                language: "en".to_owned(),
                app_language: Language::De,
                live_typing: false,
                live_mode: LiveMode::Words,
                press_enter: true,
                copy_to_clipboard: true,
                keep_recordings: DEFAULT_KEEP_RECORDINGS,
                autostart: false,
                show_pill: true,
                show_tray_icon: true,
                notice_accepted: 0,
            }
        );
        assert_eq!(
            Settings::default().second_hotkey,
            "",
            "the default has no second key"
        );
        assert_eq!(Settings::default().second_microphone, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_key_and_microphone_are_stored_in_camel_case_and_survive_save_and_load() {
        let dir = temp_dir("second");
        let settings = Settings {
            second_hotkey: "Ctrl+Alt+KeyM".to_owned(),
            second_microphone: Some("Headset (USB)".to_owned()),
            ..Settings::default()
        };
        save(&dir, &settings).unwrap();
        let text = fs::read_to_string(file_path(&dir)).unwrap();
        assert!(
            text.contains(r#""secondHotkey": "Ctrl+Alt+KeyM""#),
            "{text}"
        );
        assert!(
            text.contains(r#""secondMicrophone": "Headset (USB)""#),
            "{text}"
        );
        assert_eq!(
            load(&dir),
            settings,
            "the stored second key or microphone was lost"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_key_equal_to_the_first_is_rejected() {
        // Equal as the parser sees them: case and spacing do not matter.
        for hotkey in [
            "Ctrl+Shift+Space",
            "ctrl+shift+space",
            "Shift + Ctrl + Space",
            "CONTROL+SHIFT+SPACE",
        ] {
            let result = second(hotkey).validate();
            assert_eq!(
                result,
                Err(i18n::text("secondKey.sameAsFirst")),
                "{hotkey} is the first hotkey"
            );
        }
        assert!(second("Ctrl+Shift+KeyD").validate().is_ok());
    }

    #[test]
    fn unsupported_second_key_is_rejected() {
        assert_eq!(
            second("Ctrl+Nonsense").validate(),
            Err(i18n::text_with(
                "hotkey.unsupported",
                &[("hotkey", "Ctrl+Nonsense")]
            ))
        );
    }

    #[test]
    fn an_empty_second_key_means_not_set_and_is_valid() {
        assert!(second("").validate().is_ok());
        assert!(second("   ").validate().is_ok());
        assert!(second("F9").validate().is_ok());
    }

    #[test]
    fn enter_cannot_be_the_second_key_while_enter_is_pressed_after_sending() {
        let with = |hotkey: &str, press_enter: bool| Settings {
            second_hotkey: hotkey.to_owned(),
            press_enter,
            ..Settings::default()
        };
        assert!(with("Enter", true).validate().is_err(), "Enter");
        assert!(with("numpadenter", true).validate().is_err(), "NumpadEnter");
        assert!(with("Ctrl+Enter", true).validate().is_ok());
        assert!(with("Enter", false).validate().is_ok());
    }

    #[test]
    fn both_shortcuts_are_registered_only_when_the_second_is_set() {
        assert_eq!(
            Settings::default().shortcuts(),
            [(Hotkey::First, "Ctrl+Shift+Space")],
            "no second key: only the first is registered"
        );
        assert_eq!(
            second("  ").shortcuts(),
            [(Hotkey::First, "Ctrl+Shift+Space")]
        );
        assert_eq!(
            second("F9").shortcuts(),
            [(Hotkey::First, "Ctrl+Shift+Space"), (Hotkey::Second, "F9")]
        );
    }

    #[test]
    fn each_shortcut_maps_to_its_key() {
        let settings = second("Ctrl+Alt+KeyM");
        let pressed = |hotkey: &str| hotkey.parse::<Shortcut>().unwrap();
        assert_eq!(
            settings.hotkey_of(&pressed("Ctrl+Shift+Space")),
            Hotkey::First
        );
        assert_eq!(
            settings.hotkey_of(&pressed("Ctrl+Alt+KeyM")),
            Hotkey::Second
        );
        // Without a second key every press is the first key, as before.
        assert_eq!(
            Settings::default().hotkey_of(&pressed("Ctrl+Alt+KeyM")),
            Hotkey::First
        );
    }

    #[test]
    fn each_key_records_from_its_own_microphone() {
        let settings = Settings {
            microphone: Some("Desk (USB)".to_owned()),
            second_hotkey: "F9".to_owned(),
            second_microphone: Some("Headset (USB)".to_owned()),
            ..Settings::default()
        };
        assert_eq!(settings.microphone_for(Hotkey::First), Some("Desk (USB)"));
        assert_eq!(
            settings.microphone_for(Hotkey::Second),
            Some("Headset (USB)")
        );
        let default_second = Settings {
            microphone: Some("Desk (USB)".to_owned()),
            ..settings
        };
        let default_second = Settings {
            second_microphone: None,
            ..default_second
        };
        assert_eq!(
            default_second.microphone_for(Hotkey::Second),
            None,
            "no second microphone chosen: the Windows default"
        );
    }

    // N1 (2026-12-08): the live mode of the Claude route.

    /// A file written before the live mode existed keeps every value and types word by word.
    #[test]
    fn file_without_live_mode_loads_words_and_keeps_its_values() {
        let dir = temp_dir("nolivemode");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            file_path(&dir),
            r#"{"provider":"codex","microphone":"Mikrofon (USB)","hotkey":"Pause","secondHotkey":"F9","language":"en","appLanguage":"de","liveTyping":false,"pressEnter":true,"copyToClipboard":true,"autostart":false}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.live_mode, LiveMode::Words, "the default is words");
        assert_eq!(
            loaded,
            Settings {
                provider: Provider::Codex,
                microphone: Some("Mikrofon (USB)".to_owned()),
                hotkey: "Pause".to_owned(),
                second_hotkey: "F9".to_owned(),
                second_microphone: None,
                language: "en".to_owned(),
                app_language: Language::De,
                live_typing: false,
                live_mode: LiveMode::Words,
                press_enter: true,
                copy_to_clipboard: true,
                keep_recordings: DEFAULT_KEEP_RECORDINGS,
                autostart: false,
                show_pill: true,
                show_tray_icon: true,
                notice_accepted: 0,
            }
        );
        assert_eq!(Settings::default().live_mode, LiveMode::Words);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_mode_is_stored_in_camel_case_and_survives_save_and_load() {
        let dir = temp_dir("livemode");
        let settings = Settings {
            live_mode: LiveMode::Sentences,
            ..Settings::default()
        };
        save(&dir, &settings).unwrap();
        let text = fs::read_to_string(file_path(&dir)).unwrap();
        assert!(text.contains(r#""liveMode": "sentences""#), "{text}");
        assert_eq!(load(&dir).live_mode, LiveMode::Sentences);
        let words = Settings::default();
        save(&dir, &words).unwrap();
        let text = fs::read_to_string(file_path(&dir)).unwrap();
        assert!(text.contains(r#""liveMode": "words""#), "{text}");
        assert_eq!(load(&dir).live_mode, LiveMode::Words);
        let _ = fs::remove_dir_all(&dir);
    }

    /// An unknown or malformed value falls back to words, as an unknown app language falls back
    /// to the system language, and keeps every other value.
    #[test]
    fn unknown_live_mode_falls_back_to_words_and_keeps_the_rest() {
        let dir = temp_dir("badlivemode");
        fs::create_dir_all(&dir).unwrap();
        for value in [r#""letters""#, "42", "null"] {
            fs::write(
                file_path(&dir),
                format!(r#"{{"liveMode":{value},"provider":"codex","hotkey":"F9"}}"#),
            )
            .unwrap();
            let loaded = load(&dir);
            assert_eq!(loaded.live_mode, LiveMode::Words, "{value}");
            assert_eq!(loaded.provider, Provider::Codex, "{value}");
            assert_eq!(loaded.hotkey, "F9", "{value}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_from_before_the_display_switches_shows_pill_and_tray_icon() {
        let old: Settings =
            serde_json::from_str(r#"{"provider":"codex","autostart":false}"#).unwrap();
        assert!(old.show_pill);
        assert!(old.show_tray_icon);
        let pill_off: Settings = serde_json::from_str(r#"{"showPill":false}"#).unwrap();
        assert!(!pill_off.show_pill);
        assert!(pill_off.show_tray_icon);
    }

    #[test]
    fn both_display_switches_off_survive_save_and_load() {
        let dir = temp_dir("display");
        let settings = Settings {
            show_pill: false,
            show_tray_icon: false,
            ..Settings::default()
        };
        save(&dir, &settings).unwrap();
        let json = fs::read_to_string(file_path(&dir)).unwrap();
        assert!(json.contains("\"showPill\": false"), "{json}");
        assert!(json.contains("\"showTrayIcon\": false"), "{json}");
        assert_eq!(load(&dir), settings);
        let _ = fs::remove_dir_all(&dir);
    }

    // 2026-12-13: keeping the newest dictations as audio and text (merged spec M2, AC-01, AC-08).

    /// A file written before the option existed keeps every value and keeps the newest 5.
    #[test]
    fn file_without_keep_recordings_loads_five_and_keeps_its_values() {
        let dir = temp_dir("nokeep");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            file_path(&dir),
            r#"{"provider":"codex","microphone":"Mikrofon (USB)","hotkey":"Pause","secondHotkey":"F9","language":"en","appLanguage":"de","liveTyping":false,"liveMode":"sentences","pressEnter":true,"copyToClipboard":true,"autostart":false,"showPill":false,"showTrayIcon":false}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.keep_recordings, 5, "a missing value must load as 5");
        assert_eq!(
            loaded,
            Settings {
                provider: Provider::Codex,
                microphone: Some("Mikrofon (USB)".to_owned()),
                hotkey: "Pause".to_owned(),
                second_hotkey: "F9".to_owned(),
                second_microphone: None,
                language: "en".to_owned(),
                app_language: Language::De,
                live_typing: false,
                live_mode: LiveMode::Sentences,
                press_enter: true,
                copy_to_clipboard: true,
                keep_recordings: 5,
                autostart: false,
                show_pill: false,
                show_tray_icon: false,
                notice_accepted: 0,
            }
        );
        assert_eq!(Settings::default().keep_recordings, 5, "the default is 5");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Any value that is not one of the choices loads as 5 and keeps every other value.
    #[test]
    fn keep_recordings_outside_the_choices_loads_five_and_keeps_the_rest() {
        let dir = temp_dir("badkeep");
        fs::create_dir_all(&dir).unwrap();
        for value in [
            "2",
            "3",
            "15",
            "21",
            "100",
            "-1",
            "4294967301",
            "5.5",
            r#""5""#,
            r#""off""#,
            "null",
            "[5]",
            "{}",
        ] {
            fs::write(
                file_path(&dir),
                format!(r#"{{"keepRecordings":{value},"provider":"codex","hotkey":"F9"}}"#),
            )
            .unwrap();
            let loaded = load(&dir);
            assert_eq!(loaded.keep_recordings, 5, "{value}");
            assert_eq!(loaded.provider, Provider::Codex, "{value}");
            assert_eq!(loaded.hotkey, "F9", "{value}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// The first build of the option (PR #3) stored an on/off switch that kept the newest 20.
    #[test]
    fn a_keep_recordings_switch_from_the_first_build_loads_as_twenty_or_off() {
        let dir = temp_dir("boolkeep");
        fs::create_dir_all(&dir).unwrap();
        for (stored, expected) in [("true", 20), ("false", 0)] {
            fs::write(
                file_path(&dir),
                format!(r#"{{"keepRecordings":{stored},"provider":"codex","hotkey":"F9"}}"#),
            )
            .unwrap();
            let loaded = load(&dir);
            assert_eq!(loaded.keep_recordings, expected, "{stored}");
            assert_eq!(loaded.provider, Provider::Codex, "{stored}");
            assert_eq!(loaded.hotkey, "F9", "{stored}");
            // Saved again, it is a number from then on.
            save(&dir, &loaded).unwrap();
            let text = fs::read_to_string(file_path(&dir)).unwrap();
            assert!(
                text.contains(&format!(r#""keepRecordings": {expected}"#)),
                "{text}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_keep_recordings_choice_is_stored_as_a_number_in_camel_case_and_survives_save_and_load()
    {
        let dir = temp_dir("keep");
        for keep in KEEP_RECORDINGS {
            let settings = Settings {
                keep_recordings: keep,
                ..Settings::default()
            };
            assert!(settings.validate().is_ok(), "{keep} is a choice");
            save(&dir, &settings).unwrap();
            let text = fs::read_to_string(file_path(&dir)).unwrap();
            assert!(
                text.contains(&format!(r#""keepRecordings": {keep}"#)),
                "{text}"
            );
            assert_eq!(load(&dir), settings, "keepRecordings {keep} was not kept");
        }
        assert_eq!(KEEP_RECORDINGS, [0, 1, 5, 10, 20]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Lowering the number or switching it off only changes the settings file: no recording is
    /// deleted; the oldest go only when the next dictation is kept.
    #[test]
    fn lowering_or_switching_off_keep_recordings_deletes_no_recording() {
        let dir = temp_dir("lowerkeep");
        let folder = dir.join("recordings");
        fs::create_dir_all(&folder).unwrap();
        let names: Vec<String> = (0..20)
            .flat_map(|minute| {
                [
                    format!("2026-12-13_10-{minute:02}-00.wav"),
                    format!("2026-12-13_10-{minute:02}-00.txt"),
                ]
            })
            .collect();
        for name in &names {
            fs::write(folder.join(name), name.as_bytes()).unwrap();
        }
        for keep in [20, 10, 5, 1, 0] {
            let settings = Settings {
                keep_recordings: keep,
                ..Settings::default()
            };
            save(&dir, &settings).unwrap();
            assert_eq!(load(&dir).keep_recordings, keep);
            for name in &names {
                assert_eq!(
                    fs::read(folder.join(name)).ok().as_deref(),
                    Some(name.as_bytes()),
                    "saving keepRecordings {keep} touched {name}"
                );
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    // 2026-12-13 (spec c, D3): the risk notice is accepted once and stays accepted.

    /// AC-03: a file written before the notice existed keeps every value, and the notice counts as
    /// not accepted.
    #[test]
    fn file_without_notice_accepted_keeps_its_values_and_has_the_notice_not_accepted() {
        let dir = temp_dir("nonotice");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            file_path(&dir),
            r#"{"provider":"codex","microphone":"Mikrofon (USB)","hotkey":"Pause","secondHotkey":"F9","secondMicrophone":"Headset (USB)","language":"en","appLanguage":"de","liveTyping":false,"liveMode":"sentences","pressEnter":true,"copyToClipboard":true,"keepRecordings":10,"autostart":false,"showPill":false,"showTrayIcon":false}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert!(
            !loaded.has_accepted_notice(),
            "a file without noticeAccepted must not count as accepted"
        );
        assert_eq!(
            loaded,
            Settings {
                provider: Provider::Codex,
                microphone: Some("Mikrofon (USB)".to_owned()),
                hotkey: "Pause".to_owned(),
                second_hotkey: "F9".to_owned(),
                second_microphone: Some("Headset (USB)".to_owned()),
                language: "en".to_owned(),
                app_language: Language::De,
                live_typing: false,
                live_mode: LiveMode::Sentences,
                press_enter: true,
                copy_to_clipboard: true,
                keep_recordings: 10,
                autostart: false,
                show_pill: false,
                show_tray_icon: false,
                notice_accepted: 0,
            }
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// AC-03: a value that is not an unsigned number counts as not accepted and keeps every other
    /// value.
    #[test]
    fn unreadable_notice_accepted_counts_as_not_accepted_and_keeps_the_rest() {
        let dir = temp_dir("badnotice");
        fs::create_dir_all(&dir).unwrap();
        for value in [
            r#""1""#,
            r#""yes""#,
            "true",
            "-1",
            "1.5",
            "4294967297",
            "null",
            "[1]",
            "{}",
        ] {
            fs::write(
                file_path(&dir),
                format!(r#"{{"noticeAccepted":{value},"provider":"codex","hotkey":"F9"}}"#),
            )
            .unwrap();
            let loaded = load(&dir);
            assert!(!loaded.has_accepted_notice(), "{value} counted as accepted");
            assert_eq!(loaded.notice_accepted, 0, "{value}");
            assert_eq!(loaded.provider, Provider::Codex, "{value}");
            assert_eq!(loaded.hotkey, "F9", "{value}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// AC-04: new settings have the notice not accepted.
    #[test]
    fn the_notice_is_not_accepted_by_default() {
        assert_eq!(NOTICE_VERSION, 1);
        assert_eq!(Settings::default().notice_accepted, 0);
        assert!(
            !Settings::default().has_accepted_notice(),
            "default settings must not count as accepted"
        );
        let dir = temp_dir("nofilenotice");
        assert!(!load(&dir).has_accepted_notice(), "no file: not accepted");
    }

    /// AC-08: accepting stores noticeAccepted = NOTICE_VERSION in camelCase, keeps every other value
    /// and counts as accepted from then on, also after loading the file again.
    #[test]
    fn accepting_the_notice_stores_it_and_keeps_the_other_values() {
        let dir = temp_dir("acceptnotice");
        let before = Settings {
            provider: Provider::Codex,
            hotkey: "F9".to_owned(),
            keep_recordings: 10,
            show_pill: false,
            ..Settings::default()
        };
        save(&dir, &before).unwrap();
        let accepted = accept_notice(&dir, &before).unwrap();
        assert_eq!(
            accepted,
            Settings {
                notice_accepted: NOTICE_VERSION,
                ..before.clone()
            }
        );
        assert!(accepted.has_accepted_notice());
        let text = fs::read_to_string(file_path(&dir)).unwrap();
        assert!(text.contains(r#""noticeAccepted": 1"#), "{text}");
        assert_eq!(load(&dir), accepted, "the stored acceptance was lost");
        assert!(load(&dir).has_accepted_notice());
        let _ = fs::remove_dir_all(&dir);
    }

    /// AC-09: a save from the settings window neither resets an accepted notice nor accepts one.
    #[test]
    fn a_save_from_the_window_keeps_the_stored_notice_state() {
        let dir = temp_dir("windownotice");
        let stored = Settings {
            notice_accepted: NOTICE_VERSION,
            ..Settings::default()
        };
        // The window sends its settings, here without the field and with a changed route.
        let sent: Settings = serde_json::from_str(r#"{"provider":"codex","hotkey":"F9"}"#).unwrap();
        let saved = sent.with_notice_of(&stored);
        assert_eq!(saved.notice_accepted, 1, "a save reset the accepted notice");
        assert_eq!(saved.provider, Provider::Codex);
        assert_eq!(saved.hotkey, "F9");
        save(&dir, &saved).unwrap();
        assert_eq!(load(&dir).notice_accepted, 1);
        assert!(load(&dir).has_accepted_notice());
        // Nor can a save accept it.
        let claims: Settings =
            serde_json::from_str(r#"{"noticeAccepted":1,"provider":"codex"}"#).unwrap();
        let saved = claims.with_notice_of(&Settings::default());
        assert!(!saved.has_accepted_notice(), "a save accepted the notice");
        let _ = fs::remove_dir_all(&dir);
    }
}
