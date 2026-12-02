//! Steam: library folders and installed games.

use std::fs;
use std::path::{Path, PathBuf};

use super::vdf::{self, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamApp {
    pub appid: u32,
    pub name: String,
    /// Full folder of the game, e.g. `E:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive`.
    pub install_dir: PathBuf,
}

/// Library roots listed in libraryfolders.vdf.
pub fn library_roots(libraryfolders_text: &str) -> Vec<PathBuf> {
    let Ok(top) = vdf::parse(libraryfolders_text) else {
        return Vec::new();
    };
    let Some(Value::Map(folders)) = vdf::get(&top, "libraryfolders") else {
        return Vec::new();
    };
    folders
        .iter()
        .filter_map(|(_, value)| match value {
            Value::Map(entry) => vdf::get_str(entry, "path").map(PathBuf::from),
            Value::Str(_) => None,
        })
        .collect()
}

/// Parses one appmanifest_*.acf. `steamapps` is the folder that holds the manifest.
pub fn parse_app_manifest(text: &str, steamapps: &Path) -> Option<SteamApp> {
    let top = vdf::parse(text).ok()?;
    let Value::Map(state) = vdf::get(&top, "AppState")? else {
        return None;
    };
    let appid = vdf::get_str(state, "appid")?.parse().ok()?;
    let name = vdf::get_str(state, "name")?.to_string();
    let installdir = vdf::get_str(state, "installdir")?;
    if installdir.is_empty() {
        return None;
    }
    Some(SteamApp {
        appid,
        name,
        install_dir: steamapps.join("common").join(installdir),
    })
}

/// Steam items that are not games people launch: runtimes, SDKs, servers, tools.
pub fn is_tool(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "redistributable",
        "steamworks",
        "proton",
        "steam linux runtime",
        "soundtrack",
        "dedicated server",
        "sdk",
        "beta",
        "tool",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// Reads all libraries under a Steam root and returns the games found.
/// A missing folder or manifest is skipped, never an error.
pub fn scan(steam_root: &Path) -> Vec<SteamApp> {
    let mut libraries = vec![steam_root.to_path_buf()];
    if let Ok(text) = fs::read_to_string(steam_root.join("steamapps").join("libraryfolders.vdf")) {
        for root in library_roots(&text) {
            if !libraries.contains(&root) {
                libraries.push(root);
            }
        }
    }

    let mut apps = Vec::new();
    for root in libraries {
        let steamapps = root.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            if !(file.starts_with("appmanifest_") && file.ends_with(".acf")) {
                continue;
            }
            if let Ok(text) = fs::read_to_string(entry.path()) {
                if let Some(app) = parse_app_manifest(&text, &steamapps) {
                    if !is_tool(&app.name) {
                        apps.push(app);
                    }
                }
            }
        }
    }
    apps.sort_by(|a, b| a.name.cmp(&b.name));
    apps.dedup_by_key(|a| a.appid);
    apps
}

/// Steam install folder from the registry, falling back to the default path.
pub fn steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam") {
            if let Ok(path) = key.get_value::<String, _>("SteamPath") {
                let p = PathBuf::from(path.replace('/', "\\"));
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    let default = PathBuf::from(r"C:\Program Files (x86)\Steam");
    default.is_dir().then_some(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBS: &str = r#"
"libraryfolders"
{
    "0" { "path" "C:\\Program Files (x86)\\Steam" }
    "1" { "path" "E:\\SteamLibrary" }
}
"#;

    const MANIFEST: &str = r#"
"AppState"
{
    "appid" "730"
    "name" "Counter-Strike: Global Offensive"
    "installdir" "Counter-Strike Global Offensive"
}
"#;

    #[test]
    fn reads_library_roots() {
        let roots = library_roots(LIBS);
        assert_eq!(roots, vec![PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"E:\SteamLibrary")]);
    }

    #[test]
    fn parses_manifest_into_install_dir() {
        let app = parse_app_manifest(MANIFEST, Path::new(r"E:\SteamLibrary\steamapps")).unwrap();
        assert_eq!(app.appid, 730);
        assert_eq!(app.name, "Counter-Strike: Global Offensive");
        assert_eq!(app.install_dir, PathBuf::from(r"E:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive"));
    }

    #[test]
    fn runtimes_and_sdks_are_not_games() {
        assert!(is_tool("Steamworks Common Redistributables"));
        assert!(is_tool("Proton 9.0"));
        assert!(is_tool("Counter-Strike 2 Dedicated Server"));
        assert!(!is_tool("Counter-Strike 2"));
        assert!(!is_tool("VALORANT"));
    }

    #[test]
    fn broken_manifest_yields_none() {
        assert!(parse_app_manifest("\"AppState\" \"oops\"", Path::new("x")).is_none());
    }
}
