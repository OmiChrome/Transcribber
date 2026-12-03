//! User settings, stored as JSON in the app config directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::Shortcut;

/// Languages offered in the UI. Claude needs a language code; Codex detects the language itself.
pub const LANGUAGES: &[&str] = &["de", "en", "fr", "es", "it", "nl", "pl", "pt", "tr"];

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub provider: Provider,
    /// Exact device name; `None` uses the Windows default input device.
    pub microphone: Option<String>,
    /// Toggle shortcut in global-hotkey syntax, e.g. "Ctrl+Shift+Space".
    pub hotkey: String,
    pub language: String,
    /// Type each final sentence while recording instead of everything on stop.
    pub live_typing: bool,
    /// Press Enter after the last text has been typed.
    pub press_enter: bool,
    /// Start with Windows (Run entry in the registry).
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: Provider::Claude,
            microphone: None,
            hotkey: "Ctrl+Shift+Space".to_owned(),
            language: "de".to_owned(),
            live_typing: true,
            press_enter: false,
            autostart: true,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !LANGUAGES.contains(&self.language.as_str()) {
            return Err(format!("Unbekannte Sprache „{}“", self.language));
        }
        if self.hotkey.trim().is_empty() {
            return Err("Tastenkürzel fehlt".to_owned());
        }
        // Any key alone or with modifiers is allowed (owner decision 2026-12-03); it only has to
        // be a key Windows can register.
        if self.hotkey.parse::<Shortcut>().is_err() {
            return Err(format!(
                "Tastenkürzel „{}“ kennt Windows nicht",
                self.hotkey
            ));
        }
        // The Enter we send after the text would trigger our own hotkey instead of the target.
        let bare_enter =
            ["enter", "numpadenter"].contains(&self.hotkey.trim().to_lowercase().as_str());
        if self.press_enter && bare_enter {
            return Err(
                "Enter allein geht nicht als Tastenkürzel, solange „Danach Enter drücken“ an ist"
                    .to_owned(),
            );
        }
        Ok(())
    }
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
            language: "en".to_owned(),
            live_typing: false,
            press_enter: true,
            autostart: false,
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
}
