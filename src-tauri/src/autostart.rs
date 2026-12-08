//! "Start with Windows": a value under HKCU\...\Run that points at this executable.

use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
};

use crate::i18n::{text, text_with};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Transcribber";
const ERROR_SUCCESS: u32 = 0;
const ERROR_FILE_NOT_FOUND: u32 = 2;

pub(crate) fn wide(text: impl Into<OsString>) -> Vec<u16> {
    text.into().encode_wide().chain(Some(0)).collect()
}

/// The Run value: the quoted executable path, so paths with spaces work.
pub fn command_line(exe: &Path) -> OsString {
    let mut line = OsString::from("\"");
    line.push(exe.as_os_str());
    line.push("\"");
    line
}

/// Adds or removes the Run entry. Removing an entry that does not exist is not an error.
pub fn apply(enabled: bool) -> Result<(), String> {
    let key = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    let status = if enabled {
        let exe = std::env::current_exe().map_err(|err| {
            eprintln!("executable path unknown: {err}");
            failed()
        })?;
        let data = wide(command_line(&exe));
        // SAFETY: all pointers come from live, NUL-terminated UTF-16 buffers; the size is in bytes.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        }
    } else {
        // SAFETY: key and value name are live, NUL-terminated UTF-16 buffers.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            status => status,
        }
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        eprintln!("Run entry not changed, Windows error {status}");
        Err(failed())
    }
}

fn failed() -> String {
    text_with("autostart.failed", &[("option", &text("autostart.label"))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_paths_with_spaces() {
        let line = command_line(Path::new(r"C:\Program Files\Transcribber\transcribber.exe"));
        assert_eq!(
            line,
            OsString::from(r#""C:\Program Files\Transcribber\transcribber.exe""#)
        );
    }

    #[test]
    fn wide_strings_are_nul_terminated() {
        assert_eq!(wide("ab"), vec![u16::from(b'a'), u16::from(b'b'), 0]);
    }
}
