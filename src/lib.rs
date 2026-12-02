//! MOUSE SMART POLYRATE core library.
//!
//! - `hardware`: HID protocol and device manager (Phase 1).
//! - `core`: process monitor, profile selection, polling controller (Phase 2).
//! - `storage`: TOML configuration.

pub mod autostart;
pub mod core;
pub mod discovery;
#[cfg(feature = "hid")]
pub mod engine;
#[cfg(feature = "hid")]
pub mod gui;
#[cfg(feature = "hid")]
pub mod tray;
pub mod hardware;
pub mod i18n;
#[cfg(feature = "hid")]
pub mod ipc;
pub mod launcher;
pub mod storage;
