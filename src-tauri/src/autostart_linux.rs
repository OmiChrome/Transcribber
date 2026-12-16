//! Starts the app at login with an XDG autostart entry (~/.config/autostart/transcribber.desktop).

use std::path::PathBuf;

use crate::i18n::{text, text_with};

fn entry_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("autostart").join("transcribber.desktop"))
}

pub fn apply(enabled: bool) -> Result<(), String> {
    let Some(path) = entry_path() else {
        return Err(failed());
    };
    let result = if enabled {
        let exe = std::env::current_exe().map_err(|_| failed())?;
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=Transcribber\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, entry))
    } else {
        match std::fs::remove_file(&path) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    };
    result.map_err(|err| {
        eprintln!("autostart entry not changed: {err}");
        failed()
    })
}

fn failed() -> String {
    text_with("autostart.failed", &[("option", &text("autostart.label"))])
}
