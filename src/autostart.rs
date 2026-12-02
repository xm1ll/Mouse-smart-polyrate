//! "Start with Windows": a value in HKCU\...\Run that launches the GUI minimized.

use std::io;
use std::path::Path;

/// Name of the Run value. Also used to find it again.
pub const VALUE_NAME: &str = "LamzuSmartRate";

/// Command line the Run value stores for an executable.
pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" --minimized", exe.display())
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .and_then(|key| key.get_value::<String, _>(VALUE_NAME))
        .is_ok()
}

#[cfg(windows)]
pub fn set_enabled(enabled: bool, exe: &Path) -> io::Result<()> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    if enabled {
        key.set_value(VALUE_NAME, &run_command(exe))
    } else {
        match key.delete_value(VALUE_NAME) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        }
    }
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool, _exe: &Path) -> io::Result<()> {
    Err(io::Error::other("autostart is only available on Windows"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_command_quotes_path_and_starts_minimized() {
        let cmd = run_command(Path::new(r"C:\Program Files\LSR\lamzu-smart-rate-gui.exe"));
        assert_eq!(cmd, r#""C:\Program Files\LSR\lamzu-smart-rate-gui.exe" --minimized"#);
    }
}
