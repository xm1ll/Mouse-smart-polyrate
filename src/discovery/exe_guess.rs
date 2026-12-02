//! Guesses the game executable inside an install folder.
//!
//! Rule: among `.exe` files, drop helpers (uninstallers, crash handlers,
//! launchers, redistributables), then pick the largest. The result is a guess
//! and should be confirmed by the user.

use std::fs;
use std::path::{Path, PathBuf};

const HELPER_WORDS: &[&str] = &[
    "unins", "uninstall", "setup", "install", "crash", "helper", "redist", "vc_redist",
    "dxsetup", "launcher", "updater", "update", "benchmark", "prereq", "eac", "be_setup",
    "battleye", "easyanticheat", "cefprocess", "webhelper", "report", "bugreport", "dotnet",
    "support", "diag",
];

pub fn is_helper(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    HELPER_WORDS.iter().any(|w| lower.contains(w))
}

/// Picks the most likely game binary from `(path, size)` pairs.
pub fn guess(files: &[(PathBuf, u64)]) -> Option<PathBuf> {
    files
        .iter()
        .filter(|(path, _)| {
            path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && path.file_name().is_some_and(|n| !is_helper(&n.to_string_lossy()))
        })
        .max_by_key(|(_, size)| *size)
        .map(|(path, _)| path.clone())
}

/// Lists `.exe` files under `dir` up to `max_depth` levels deep.
pub fn list_exes(dir: &Path, max_depth: u32) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    collect(dir, max_depth, &mut out);
    out
}

fn collect(dir: &Path, depth: u32, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect(&path, depth - 1, out);
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push((path, size));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_are_excluded() {
        assert!(is_helper("UnityCrashHandler64.exe"));
        assert!(is_helper("unins000.exe"));
        assert!(is_helper("EasyAntiCheat_Setup.exe"));
        assert!(!is_helper("cs2.exe"));
        assert!(!is_helper("VALORANT-Win64-Shipping.exe"));
    }

    #[test]
    fn picks_largest_non_helper() {
        let files = vec![
            (PathBuf::from(r"C:\g\unins000.exe"), 9_000_000),
            (PathBuf::from(r"C:\g\crash.exe"), 8_000_000),
            (PathBuf::from(r"C:\g\game.exe"), 3_000_000),
            (PathBuf::from(r"C:\g\bin\game-win64-shipping.exe"), 200_000_000),
        ];
        assert_eq!(guess(&files), Some(PathBuf::from(r"C:\g\bin\game-win64-shipping.exe")));
    }

    #[test]
    fn no_candidates_is_none() {
        let files = vec![(PathBuf::from(r"C:\g\setup.exe"), 1)];
        assert_eq!(guess(&files), None);
    }
}
