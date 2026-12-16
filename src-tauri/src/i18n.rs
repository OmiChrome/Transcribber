//! The app's user-visible text: one string table per language (`i18n/en.json`, `i18n/de.json`).
//! Rust builds every message in the current app language; both windows get the same table through
//! the `get_strings` command and the `app://language` event.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
#[cfg(windows)]
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

const EN: &str = include_str!("../i18n/en.json");
const DE: &str = include_str!("../i18n/de.json");
/// Primary language id of German in a Windows LANGID (low ten bits).
const LANG_GERMAN: u16 = 0x07;

/// The app language. Not to be confused with the dictation language (`Settings::language`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    De,
}

impl Language {
    /// German when the Windows display language is German, otherwise English.
    #[cfg(windows)]
    pub fn system() -> Self {
        // SAFETY: GetUserDefaultUILanguage has no preconditions.
        Self::from_langid(unsafe { GetUserDefaultUILanguage() })
    }

    /// German when LANG or LC_ALL starts with "de", otherwise English.
    #[cfg(not(windows))]
    pub fn system() -> Self {
        let lang = std::env::var("LC_ALL")
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var("LANG").ok())
            .unwrap_or_default();
        if lang.starts_with("de") {
            Language::De
        } else {
            Language::En
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn from_langid(langid: u16) -> Self {
        if langid & 0x3ff == LANG_GERMAN {
            Language::De
        } else {
            Language::En
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Language::En),
            "de" => Some(Language::De),
            _ => None,
        }
    }
}

/// A missing, unknown or malformed value falls back to the system language instead of making the
/// whole settings file unreadable.
impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        Ok(value
            .as_str()
            .and_then(Language::from_code)
            .unwrap_or_else(Language::system))
    }
}

/// The language every message is built in; set from the settings at start and on every change.
static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(language: Language) {
    CURRENT.store(language as u8, Ordering::SeqCst);
}

pub fn current() -> Language {
    if CURRENT.load(Ordering::SeqCst) == Language::De as u8 {
        Language::De
    } else {
        Language::En
    }
}

fn parse(source: &str) -> HashMap<String, String> {
    serde_json::from_str(source).unwrap_or_default()
}

/// The string table of one language (key to text).
pub fn table(language: Language) -> &'static HashMap<String, String> {
    static EN_TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    static DE_TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    match language {
        Language::En => EN_TABLE.get_or_init(|| parse(EN)),
        Language::De => DE_TABLE.get_or_init(|| parse(DE)),
    }
}

/// The text for `key` in the current language. A missing key shows itself, so it is noticed.
pub fn text(key: &str) -> String {
    text_with(key, &[])
}

/// Like `text`, with each `{name}` replaced by its value. Inserted values are not scanned again.
pub fn text_with(key: &str, values: &[(&str, &str)]) -> String {
    let template = table(current()).get(key).map_or(key, String::as_str);
    fill(template, values)
}

fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let value = after.find('}').and_then(|close| {
            let name = &after[..close];
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value, close))
        });
        match value {
            Some((value, close)) => {
                out.push_str(value);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// What the windows need to show the app in its current language.
#[derive(Clone, Serialize)]
pub struct Strings {
    pub language: Language,
    pub strings: &'static HashMap<String, String>,
}

impl Strings {
    pub fn current() -> Self {
        let language = current();
        Self {
            language,
            strings: table(language),
        }
    }
}

// These tests never call `set`, so other tests can rely on English messages.
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    fn keys(language: Language) -> BTreeSet<&'static str> {
        table(language).keys().map(String::as_str).collect()
    }

    fn placeholders(text: &str) -> BTreeSet<&str> {
        text.split('{')
            .skip(1)
            .filter_map(|part| part.split_once('}').map(|(name, _)| name))
            .collect()
    }

    #[test]
    fn both_tables_parse_and_are_not_empty() {
        for (name, source) in [("en", EN), ("de", DE)] {
            let parsed: Result<HashMap<String, String>, _> = serde_json::from_str(source);
            assert!(
                parsed.is_ok(),
                "i18n/{name}.json is not a flat string table"
            );
            assert!(
                !parsed.unwrap_or_default().is_empty(),
                "i18n/{name}.json is empty"
            );
        }
    }

    #[test]
    fn every_key_exists_in_both_languages() {
        let en = keys(Language::En);
        let de = keys(Language::De);
        let only_en: Vec<_> = en.difference(&de).collect();
        let only_de: Vec<_> = de.difference(&en).collect();
        assert!(
            only_en.is_empty() && only_de.is_empty(),
            "missing in de.json: {only_en:?}; missing in en.json: {only_de:?}"
        );
    }

    #[test]
    fn no_text_is_empty() {
        for language in [Language::En, Language::De] {
            let empty: Vec<_> = table(language)
                .iter()
                .filter(|(_, text)| text.trim().is_empty())
                .map(|(key, _)| key)
                .collect();
            assert!(empty.is_empty(), "{language:?}: empty texts {empty:?}");
        }
    }

    #[test]
    fn both_languages_use_the_same_placeholders() {
        for (key, en) in table(Language::En) {
            if let Some(de) = table(Language::De).get(key) {
                assert_eq!(placeholders(en), placeholders(de), "{key}");
            }
        }
    }

    #[test]
    fn copy_follows_the_typography_rules() {
        for (language, curly) in [
            (
                Language::En,
                ['\u{201C}', '\u{201D}', '\u{201E}', '\u{2019}'],
            ),
            // German quotes open with „ (U+201E) and close with “ (U+201C).
            (Language::De, ['"', '\u{201D}', '\u{2018}', '\u{2019}']),
        ] {
            for (key, text) in table(language) {
                assert!(
                    !text.contains(['\u{2013}', '\u{2014}']),
                    "{language:?} {key}: en or em dash"
                );
                assert!(
                    !text.contains(curly),
                    "{language:?} {key}: wrong quote marks"
                );
                assert!(!text.contains('!'), "{language:?} {key}: exclamation mark");
                assert_eq!(
                    text.matches('\u{201E}').count(),
                    text.matches('\u{201C}').count(),
                    "{language:?} {key}: unpaired quote marks"
                );
            }
        }
    }

    /// Every key-like string literal in the Rust and interface sources must exist in the tables, so a
    /// typo cannot show a raw key to the user.
    #[test]
    fn every_key_used_in_the_sources_exists() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let sections: BTreeSet<&str> = keys(Language::En)
            .iter()
            .filter_map(|key| key.split_once('.').map(|(section, _)| section))
            .collect();
        let mut files = Vec::new();
        let mut dirs = vec![root.join("src"), root.join("../ui")];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if matches!(
                    path.extension().and_then(|ext| ext.to_str()),
                    Some("rs" | "js" | "html")
                ) {
                    files.push(path);
                }
            }
        }
        assert!(
            files.len() > 5,
            "sources not found under {}",
            root.display()
        );
        let known = keys(Language::En);
        let mut unknown = Vec::new();
        for path in files {
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            // Every stretch between two quote marks is checked, so a quote inside a char literal
            // or a raw string cannot shift the pairing and hide a key.
            for literal in source.split('"') {
                let looks_like_key = literal.contains('.')
                    && literal
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '.')
                    && literal
                        .split_once('.')
                        .is_some_and(|(section, _)| sections.contains(section))
                    && ![".json", ".html", ".js", ".css"]
                        .iter()
                        .any(|file| literal.contains(file));
                if looks_like_key && !known.contains(literal) {
                    unknown.push(format!("{}: {literal}", path.display()));
                }
            }
        }
        assert!(
            unknown.is_empty(),
            "keys missing in the tables: {unknown:?}"
        );
    }

    #[test]
    fn german_display_language_selects_german() {
        assert_eq!(Language::from_langid(0x0407), Language::De); // de-DE
        assert_eq!(Language::from_langid(0x0C07), Language::De); // de-AT
        assert_eq!(Language::from_langid(0x0807), Language::De); // de-CH
        assert_eq!(Language::from_langid(0x0409), Language::En); // en-US
        assert_eq!(Language::from_langid(0x040C), Language::En); // fr-FR
    }

    #[test]
    fn placeholders_are_filled_once() {
        assert_eq!(
            fill(
                "{message} Not typed: \"{text}\"",
                &[("message", "Oops."), ("text", "{message}")]
            ),
            "Oops. Not typed: \"{message}\""
        );
        assert_eq!(fill("{unknown} {", &[]), "{unknown} {");
    }

    #[test]
    fn unknown_language_values_fall_back_to_the_system() {
        let parsed: Language = serde_json::from_str("\"fr\"").unwrap_or(Language::En);
        assert_eq!(parsed, Language::system());
        let parsed: Language = serde_json::from_str("42").unwrap_or(Language::En);
        assert_eq!(parsed, Language::system());
        let parsed: Language = serde_json::from_str("\"de\"").unwrap_or(Language::En);
        assert_eq!(parsed, Language::De);
    }
}
