//! Windowed launcher without a console window.
#![windows_subsystem = "windows"]

fn main() -> eframe::Result {
    lamzu_smart_rate::gui::run()
}
