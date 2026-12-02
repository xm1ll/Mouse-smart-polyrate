//! Chooses the wanted polling rate from the running processes.

use crate::storage::config::{AppProfile, Config};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateSource {
    /// A profile matched; carries its name.
    Profile(String),
    /// No profile matched; the default rate applies.
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desired {
    pub hertz: u32,
    pub source: RateSource,
}

/// Picks the profile to use among those whose executable is running.
///
/// Highest priority wins. On a tie, the profile listed first in the config wins.
/// Disabled profiles are ignored. Executable names match case-insensitively.
pub fn select<'a>(profiles: &'a [AppProfile], running: &[String]) -> Option<&'a AppProfile> {
    let mut best: Option<&AppProfile> = None;
    for profile in profiles.iter().filter(|p| p.enabled) {
        let wanted = profile.executable.to_ascii_lowercase();
        let is_running = running.iter().any(|r| r.to_ascii_lowercase() == wanted);
        if !is_running {
            continue;
        }
        match best {
            None => best = Some(profile),
            Some(current) if profile.priority > current.priority => best = Some(profile),
            Some(_) => {}
        }
    }
    best
}

/// Wanted rate in Auto mode for the given running executables.
pub fn desired_rate(config: &Config, running: &[String]) -> Desired {
    match select(&config.profiles, running) {
        Some(profile) => Desired {
            hertz: profile.polling_rate,
            source: RateSource::Profile(profile.name.clone()),
        },
        None => Desired {
            hertz: config.general.default_polling_rate,
            source: RateSource::Default,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, exe: &str, hz: u32, priority: i32, enabled: bool) -> AppProfile {
        AppProfile { name: name.into(), executable: exe.into(), polling_rate: hz, enabled, priority }
    }

    #[test]
    fn no_match_returns_none() {
        let profiles = vec![p("CS2", "cs2.exe", 8000, 100, true)];
        assert!(select(&profiles, &["chrome.exe".into()]).is_none());
    }

    #[test]
    fn matching_ignores_case() {
        let profiles = vec![p("CS2", "cs2.exe", 8000, 100, true)];
        assert!(select(&profiles, &["CS2.EXE".into()]).is_some());
    }

    #[test]
    fn higher_priority_wins() {
        let profiles = vec![
            p("Chrome", "chrome.exe", 1000, 10, true),
            p("CS2", "cs2.exe", 8000, 100, true),
        ];
        let running = vec!["chrome.exe".into(), "cs2.exe".into()];
        assert_eq!(select(&profiles, &running).unwrap().name, "CS2");
    }

    #[test]
    fn equal_priority_uses_config_order() {
        let profiles = vec![
            p("First", "a.exe", 8000, 50, true),
            p("Second", "b.exe", 1000, 50, true),
        ];
        let running = vec!["b.exe".into(), "a.exe".into()];
        assert_eq!(select(&profiles, &running).unwrap().name, "First");
    }

    #[test]
    fn disabled_profile_is_ignored() {
        let profiles = vec![p("CS2", "cs2.exe", 8000, 100, false)];
        assert!(select(&profiles, &["cs2.exe".into()]).is_none());
    }

    #[test]
    fn desired_falls_back_to_default() {
        let config = Config::default();
        let d = desired_rate(&config, &[]);
        assert_eq!(d, Desired { hertz: 1000, source: RateSource::Default });
    }
}
