//! Status file shared by the background process (tray + engine) and the GUI window.
//!
//! The background writes `status.txt` about once a second. The GUI reads it while open.
//! A missing or stale file means the background is not running.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::engine::Snapshot;
use crate::hardware::device::Battery;

/// Older than this, the status counts as stale (background stopped or stuck).
pub const STALE_AFTER: Duration = Duration::from_secs(5);

pub fn status_path() -> PathBuf {
    crate::gui::config_path().with_file_name("status.txt")
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

/// Writes the snapshot atomically (temp file, then rename), so a reader never sees half a file.
pub fn write_snapshot(snap: &Snapshot) -> std::io::Result<()> {
    let path = status_path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let battery = match snap.battery {
        Some(b) => format!("{},{}", b.percent, if b.charging { 1 } else { 0 }),
        None => String::from("-"),
    };
    let text = format!(
        "connected={}\nauto={}\nmodel={}\nrate={}\nbattery={}\nstate={}\nmessage={}\n",
        if snap.connected { 1 } else { 0 },
        if snap.auto { 1 } else { 0 },
        one_line(&snap.model),
        snap.rate.map(|hz| hz.to_string()).unwrap_or_else(|| "-".into()),
        battery,
        one_line(&snap.state),
        one_line(&snap.message),
    );
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)
}

/// Reads the snapshot. `None` when the file is missing, unreadable, or stale.
pub fn read_snapshot() -> Option<Snapshot> {
    let path = status_path();
    let modified = fs::metadata(&path).ok()?.modified().ok()?;
    let age = SystemTime::now().duration_since(modified).unwrap_or_default();
    if age > STALE_AFTER {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    Some(parse(&text))
}

fn parse(text: &str) -> Snapshot {
    let mut snap = Snapshot::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key {
            "connected" => snap.connected = value == "1",
            "auto" => snap.auto = value == "1",
            "model" => snap.model = value.to_string(),
            "rate" => snap.rate = value.parse().ok(),
            "battery" => {
                snap.battery = value.split_once(',').and_then(|(p, c)| {
                    Some(Battery { percent: p.parse().ok()?, charging: c == "1" })
                })
            }
            "state" => snap.state = value.to_string(),
            "message" => snap.message = value.to_string(),
            _ => {}
        }
    }
    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_full_status() {
        let snap = parse("connected=1\nauto=0\nmodel=Maya X (8K receiver)\nrate=8000\nbattery=87,1\nstate=normal mode\nmessage=ok\n");
        assert!(snap.connected);
        assert!(!snap.auto);
        assert_eq!(snap.model, "Maya X (8K receiver)");
        assert_eq!(snap.rate, Some(8000));
        assert_eq!(snap.battery, Some(Battery { percent: 87, charging: true }));
    }

    #[test]
    fn missing_values_stay_empty() {
        let snap = parse("rate=-\nbattery=-\n");
        assert_eq!(snap.rate, None);
        assert_eq!(snap.battery, None);
    }

    #[test]
    fn newlines_in_messages_are_flattened() {
        assert_eq!(one_line("a\nb\r\nc"), "a b  c");
    }
}
