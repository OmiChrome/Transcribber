//! Linux test build: portable, so nothing is registered to start at login.

pub fn apply(_enabled: bool) -> Result<(), String> {
    Ok(())
}
