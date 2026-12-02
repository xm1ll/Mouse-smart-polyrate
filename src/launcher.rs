//! Starts a detected game through its store client, so the store's own launch
//! path (DRM, updates, launch options) is used.

use std::io;
use std::process::Command;

use crate::discovery::{GameEntry, Launch};

/// The URI a store launch opens, for display and tests. `None` for plain executables.
pub fn launch_uri(entry: &GameEntry) -> Option<String> {
    match &entry.launch {
        Launch::SteamUri(appid) => Some(format!("steam://rungameid/{appid}")),
        Launch::EpicUri(app_name) => Some(format!(
            "com.epicgames.launcher://apps/{app_name}?action=launch&silent=true"
        )),
        Launch::Exe(_) => None,
    }
}

/// Starts the game: a store URI through the shell, or the executable itself
/// in its own folder for games found in user folders.
pub fn launch(entry: &GameEntry) -> io::Result<()> {
    if let Launch::Exe(path) = &entry.launch {
        if !path.is_file() {
            return Err(io::Error::other("исполняемый файл не найден"));
        }
        let dir = path.parent().unwrap_or(path.as_path());
        return Command::new(path).current_dir(dir).spawn().map(|_| ());
    }
    let uri = launch_uri(entry).ok_or_else(|| io::Error::other("no launch target"))?;
    Command::new("explorer.exe").arg(uri).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::{Source};
    use std::path::PathBuf;

    fn entry(launch: Launch) -> GameEntry {
        GameEntry {
            name: "x".into(),
            source: Source::Steam,
            executable: None,
            install_dir: PathBuf::from("."),
            launch,
        }
    }

    #[test]
    fn steam_uri() {
        assert_eq!(launch_uri(&entry(Launch::SteamUri(730))).unwrap(), "steam://rungameid/730");
    }

    #[test]
    fn epic_uri() {
        assert_eq!(
            launch_uri(&entry(Launch::EpicUri("abc".into()))).unwrap(),
            "com.epicgames.launcher://apps/abc?action=launch&silent=true"
        );
    }
}
