//! TOML configuration: parsing, validation, and safe loading.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MIN_CHECK_INTERVAL_MS: u64 = 100;
pub const MAX_CHECK_INTERVAL_MS: u64 = 10_000;
pub const DEFAULT_DEBOUNCE_TICKS: u32 = 2;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("cannot read config: {0}")]
    Io(String),
    #[error("config is not valid TOML: {0}")]
    Parse(String),
    #[error("invalid config: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StartupMode {
    #[default]
    Auto,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct General {
    pub enabled: bool,
    pub default_polling_rate: u32,
    pub check_interval_ms: u64,
    #[serde(default)]
    pub startup_mode: StartupMode,
    /// Consecutive checks that must agree before a switch is sent.
    #[serde(default = "default_debounce")]
    pub debounce_ticks: u32,
    /// Folders the user picked for game search. Each subfolder is treated as one game.
    #[serde(default)]
    pub scan_folders: Vec<String>,
    /// Interface language: "ru" or "en".
    #[serde(default = "default_language")]
    pub language: String,
    /// Unused since the tray moved to the background process, which always stays running.
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    /// Open hidden in the tray at startup.
    #[serde(default)]
    pub start_minimized: bool,
}

fn default_language() -> String {
    "ru".into()
}

fn default_debounce() -> u32 {
    DEFAULT_DEBOUNCE_TICKS
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppProfile {
    pub name: String,
    pub executable: String,
    pub polling_rate: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub priority: i32,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub general: General,
    #[serde(default, rename = "profiles")]
    pub profiles: Vec<AppProfile>,
}

impl Config {
    pub fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        let config: Config = toml::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        toml::to_string_pretty(self).map_err(|e| ConfigError::Parse(e.to_string()))
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        let g = &self.general;
        if g.default_polling_rate == 0 {
            return Err(ConfigError::Invalid("default_polling_rate must be above 0".into()));
        }
        if !(MIN_CHECK_INTERVAL_MS..=MAX_CHECK_INTERVAL_MS).contains(&g.check_interval_ms) {
            return Err(ConfigError::Invalid(format!(
                "check_interval_ms must be between {MIN_CHECK_INTERVAL_MS} and {MAX_CHECK_INTERVAL_MS}"
            )));
        }
        if g.debounce_ticks == 0 {
            return Err(ConfigError::Invalid("debounce_ticks must be at least 1".into()));
        }

        let mut seen = HashSet::new();
        for p in &self.profiles {
            if p.name.trim().is_empty() {
                return Err(ConfigError::Invalid("profile name must not be empty".into()));
            }
            let exe = p.executable.trim();
            if exe.is_empty() || exe.contains(['/', '\\']) {
                return Err(ConfigError::Invalid(format!(
                    "profile `{}`: executable must be a file name like cs2.exe",
                    p.name
                )));
            }
            if p.polling_rate == 0 {
                return Err(ConfigError::Invalid(format!("profile `{}`: polling_rate must be above 0", p.name)));
            }
            if !seen.insert(exe.to_ascii_lowercase()) {
                return Err(ConfigError::Invalid(format!("executable `{exe}` is listed twice")));
            }
        }
        Ok(())
    }

    /// Loads a config file. A missing or broken file never aborts the app:
    /// the caller gets the default config plus the reason it was not used.
    pub fn load_or_default(path: &Path) -> (Config, Option<ConfigError>) {
        match fs::read_to_string(path) {
            Ok(text) => match Config::from_toml_str(&text) {
                Ok(config) => (config, None),
                Err(err) => (Config::default(), Some(err)),
            },
            Err(err) => (Config::default(), Some(ConfigError::Io(err.to_string()))),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            general: General {
                enabled: true,
                default_polling_rate: 1000,
                check_interval_ms: 500,
                startup_mode: StartupMode::Auto,
                debounce_ticks: DEFAULT_DEBOUNCE_TICKS,
                scan_folders: Vec::new(),
                language: default_language(),
                close_to_tray: true,
                start_minimized: false,
            },
            profiles: Vec::new(),
        }
    }
}
