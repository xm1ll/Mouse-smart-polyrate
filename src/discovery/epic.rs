//! Epic Games Launcher: installed game manifests (.item JSON files).

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicGame {
    pub app_name: String,
    pub name: String,
    pub install_dir: PathBuf,
    pub executable: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ItemFile {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    install_location: String,
    #[serde(default)]
    launch_executable: String,
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default, rename = "bIsApplication")]
    b_is_application: bool,
}

/// Parses one .item file. DLC and add-ons (which name a main game) are skipped.
pub fn parse_item(text: &str) -> Option<EpicGame> {
    let item: ItemFile = serde_json::from_str(text).ok()?;
    if !item.b_is_application || !item.main_game_app_name.is_empty() {
        return None;
    }
    if item.display_name.is_empty() || item.install_location.is_empty() || item.launch_executable.is_empty() {
        return None;
    }
    Some(EpicGame {
        app_name: item.app_name,
        name: item.display_name,
        install_dir: PathBuf::from(item.install_location),
        executable: item.launch_executable,
    })
}

/// Default manifests folder of the Epic launcher.
pub fn manifests_dir() -> PathBuf {
    PathBuf::from(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests")
}

pub fn scan(dir: &Path) -> Vec<EpicGame> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut games: Vec<EpicGame> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("item")))
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .filter_map(|text| parse_item(&text))
        .collect();
    games.sort_by(|a, b| a.name.cmp(&b.name));
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = r#"{
        "FormatVersion": 0,
        "LaunchExecutable": "dowser.exe",
        "bIsApplication": true,
        "DisplayName": "Cities Skylines",
        "InstallLocation": "D:\\papka\\CitiesSkylines",
        "AppName": "bcbc03d8812a44c18f41cf7d5f849265",
        "MainGameAppName": ""
    }"#;

    #[test]
    fn parses_installed_game() {
        let g = parse_item(GAME).unwrap();
        assert_eq!(g.name, "Cities Skylines");
        assert_eq!(g.executable, "dowser.exe");
        assert_eq!(g.install_dir, PathBuf::from(r"D:\papka\CitiesSkylines"));
    }

    #[test]
    fn dlc_is_skipped() {
        let dlc = GAME.replace("\"MainGameAppName\": \"\"", "\"MainGameAppName\": \"abc\"");
        assert!(parse_item(&dlc).is_none());
    }

    #[test]
    fn non_application_is_skipped() {
        let tool = GAME.replace("\"bIsApplication\": true", "\"bIsApplication\": false");
        assert!(parse_item(&tool).is_none());
    }

    #[test]
    fn broken_json_is_skipped() {
        assert!(parse_item("{ not json").is_none());
    }
}
