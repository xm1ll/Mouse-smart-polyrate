//! Windowed launcher without a console window.
#![windows_subsystem = "windows"]

fn main() -> eframe::Result {
    mouse_smart_polyrate::gui::migrate_legacy_dir();
    mouse_smart_polyrate::gui::run()
}
