use std::fs;

use mouse_smart_polyrate::storage::config::{Config, ConfigError, StartupMode};

const VALID: &str = r#"
[general]
enabled = true
default_polling_rate = 1000
check_interval_ms = 500
startup_mode = "auto"

[[profiles]]
name = "Counter-Strike 2"
executable = "cs2.exe"
polling_rate = 8000
enabled = true
priority = 100

[[profiles]]
name = "Chrome"
executable = "chrome.exe"
polling_rate = 1000
enabled = true
priority = 10
"#;

#[test]
fn parses_the_spec_example() {
    let c = Config::from_toml_str(VALID).unwrap();
    assert_eq!(c.general.default_polling_rate, 1000);
    assert_eq!(c.general.startup_mode, StartupMode::Auto);
    assert_eq!(c.general.debounce_ticks, 2);
    assert_eq!(c.profiles.len(), 2);
    assert_eq!(c.profiles[0].executable, "cs2.exe");
}

#[test]
fn optional_profile_fields_have_defaults() {
    let text = r#"
[general]
enabled = true
default_polling_rate = 1000
check_interval_ms = 500

[[profiles]]
name = "X"
executable = "x.exe"
polling_rate = 4000
"#;
    let c = Config::from_toml_str(text).unwrap();
    assert!(c.profiles[0].enabled);
    assert_eq!(c.profiles[0].priority, 0);
}

#[test]
fn round_trip_through_toml_keeps_content() {
    let c = Config::from_toml_str(VALID).unwrap();
    let text = c.to_toml_string().unwrap();
    assert_eq!(Config::from_toml_str(&text).unwrap(), c);
}

#[test]
fn rejects_broken_toml() {
    assert!(matches!(Config::from_toml_str("[general"), Err(ConfigError::Parse(_))));
}

#[test]
fn rejects_unknown_key() {
    let text = VALID.replace("enabled = true\ndefault", "enabled = true\nmystery = 1\ndefault");
    assert!(matches!(Config::from_toml_str(&text), Err(ConfigError::Parse(_))));
}

#[test]
fn rejects_duplicate_executable_case_insensitively() {
    let text = format!("{VALID}\n[[profiles]]\nname = \"Dup\"\nexecutable = \"CS2.EXE\"\npolling_rate = 1000\n");
    assert!(matches!(Config::from_toml_str(&text), Err(ConfigError::Invalid(_))));
}

#[test]
fn rejects_executable_with_path() {
    let text = VALID.replace("cs2.exe", "C:/games/cs2.exe");
    assert!(matches!(Config::from_toml_str(&text), Err(ConfigError::Invalid(_))));
}

#[test]
fn rejects_zero_rate_and_bad_interval() {
    let zero = VALID.replace("default_polling_rate = 1000", "default_polling_rate = 0");
    assert!(matches!(Config::from_toml_str(&zero), Err(ConfigError::Invalid(_))));
    let fast = VALID.replace("check_interval_ms = 500", "check_interval_ms = 5");
    assert!(matches!(Config::from_toml_str(&fast), Err(ConfigError::Invalid(_))));
}

#[test]
fn corrupt_file_falls_back_to_defaults_and_reports_why() {
    let dir = std::env::temp_dir().join(format!("msp-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("broken.toml");
    fs::write(&path, "this is = [not toml").unwrap();
    let (config, err) = Config::load_or_default(&path);
    assert_eq!(config, Config::default());
    assert!(matches!(err, Some(ConfigError::Parse(_))));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn missing_file_falls_back_to_defaults() {
    let path = std::env::temp_dir().join("msp-definitely-missing-file.toml");
    let (config, err) = Config::load_or_default(&path);
    assert_eq!(config, Config::default());
    assert!(matches!(err, Some(ConfigError::Io(_))));
}
