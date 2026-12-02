//! Finds installed games on this PC (Steam, Epic, user folders) and knows how to launch them.

pub mod epic;
pub mod exe_guess;
pub mod steam;
pub mod vdf;

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Steam,
    Epic,
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    /// Opened through the Steam client: `steam://rungameid/<appid>`.
    SteamUri(u32),
    /// Opened through the Epic launcher: `com.epicgames.launcher://apps/<AppName>?action=launch`.
    EpicUri(String),
    /// Started directly from its executable, found in a user-chosen folder.
    Exe(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEntry {
    pub name: String,
    pub source: Source,
    /// File name used for profile matching, e.g. `cs2.exe`. `None` if no binary was found.
    pub executable: Option<String>,
    pub install_dir: PathBuf,
    pub launch: Launch,
}

/// True for a Windows executable file name (`.exe`, any case).
pub fn is_exe_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".exe")
}

/// Each immediate subfolder of `root` is one game. The executable is guessed
/// inside that subfolder. Folders with no game-like executable are still listed,
/// so the user can see them, but they have no profile name until chosen.
pub fn scan_folder(root: &Path) -> Vec<GameEntry> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut games = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if steam::is_tool(&name) {
            continue;
        }
        let exe_path = exe_guess::guess(&exe_guess::list_exes(&dir, 3));
        let executable = exe_path
            .as_ref()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        let launch = exe_path.map(Launch::Exe).unwrap_or_else(|| Launch::Exe(dir.clone()));
        games.push(GameEntry {
            name,
            source: Source::Folder,
            executable,
            install_dir: dir,
            launch,
        });
    }
    games.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    games
}

/// Scans Steam, Epic and the user's folders. Games with no guessable executable
/// are kept (Steam and Epic can still be launched by URI); duplicates by
/// executable are dropped.
pub fn scan_all(user_folders: &[PathBuf]) -> Vec<GameEntry> {
    let mut entries = Vec::new();

    if let Some(root) = steam::steam_root() {
        for app in steam::scan(&root) {
            let executable = exe_guess::guess(&exe_guess::list_exes(&app.install_dir, 3))
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
            entries.push(GameEntry {
                name: app.name,
                source: Source::Steam,
                executable,
                install_dir: app.install_dir,
                launch: Launch::SteamUri(app.appid),
            });
        }
    }

    for game in epic::scan(&epic::manifests_dir()) {
        entries.push(GameEntry {
            name: game.name,
            source: Source::Epic,
            executable: Some(game.executable),
            install_dir: game.install_dir,
            launch: Launch::EpicUri(game.app_name),
        });
    }

    for folder in user_folders {
        entries.extend(scan_folder(folder));
    }

    // Only real .exe files are games for this app: drop entries with no executable
    // or with a launcher script, shortcut, or other non-exe target.
    entries.retain(|e| e.executable.as_deref().is_some_and(is_exe_name));
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| seen.insert(e.executable.as_deref().unwrap_or_default().to_ascii_lowercase()));
    entries.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds `<tmp>/<unique>/` with the given `(relative path, size)` files.
    fn fixture(files: &[(&str, usize)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "msp-folder-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("t").replace("::", "_")
        ));
        let _ = fs::remove_dir_all(&root);
        for (rel, size) in files {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![0u8; *size]).unwrap();
        }
        root
    }

    #[test]
    fn each_subfolder_is_a_game_with_its_main_exe() {
        let root = fixture(&[
            ("MyShooter/bin/shooter-win64.exe", 5_000),
            ("MyShooter/unins000.exe", 9_000),
            ("MyShooter/crashreport.exe", 8_000),
            ("OtherGame/otherGame.exe", 3_000),
        ]);
        let games = scan_folder(&root);
        assert_eq!(games.len(), 2);
        let shooter = games.iter().find(|g| g.name == "MyShooter").unwrap();
        assert_eq!(shooter.executable.as_deref(), Some("shooter-win64.exe"));
        assert_eq!(shooter.source, Source::Folder);
        assert!(matches!(&shooter.launch, Launch::Exe(p) if p.ends_with("shooter-win64.exe")));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn only_exe_names_pass_the_filter() {
        assert!(is_exe_name("cs2.exe"));
        assert!(is_exe_name("GAME.EXE"));
        assert!(!is_exe_name("start.bat"));
        assert!(!is_exe_name("game.lnk"));
        assert!(!is_exe_name("game.exe.config"));
        assert!(!is_exe_name("README"));
    }

    #[test]
    fn missing_folder_gives_nothing() {
        assert!(scan_folder(Path::new(r"Z:\definitely\missing\folder")).is_empty());
    }

    #[test]
    fn steam_runtimes_inside_a_folder_are_skipped() {
        let root = fixture(&[("Proton 9.0/proton.exe", 1_000), ("Real/real.exe", 1_000)]);
        let names: Vec<String> = scan_folder(&root).into_iter().map(|g| g.name).collect();
        assert_eq!(names, vec!["Real".to_string()]);
        fs::remove_dir_all(&root).ok();
    }
}
