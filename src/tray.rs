//! System tray icon: hover tooltip with battery and rate, and a menu.

use tray_icon::menu::{CheckMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::i18n::tr;

pub struct Tray {
    icon: TrayIcon,
    show_item: MenuItem,
    auto_item: CheckMenuItem,
    quit_item: MenuItem,
    pub show_id: MenuId,
    pub auto_id: MenuId,
    pub quit_id: MenuId,
    last_tooltip: String,
}

/// Draws a round accent-coloured badge with a white bar. No image file needed.
fn badge_icon() -> Result<Icon, tray_icon::BadIcon> {
    const N: u32 = 32;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let d = (dx * dx + dy * dy).sqrt();
            let (r, g, b, a) = if d > 15.0 {
                (0, 0, 0, 0)
            } else if (8..24).contains(&y) && (13..=18).contains(&x) {
                (255, 255, 255, 255)
            } else {
                (0x3B, 0x82, 0xF6, 255)
            };
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }
    Icon::from_rgba(rgba, N, N)
}

impl Tray {
    pub fn new(auto_on: bool) -> Result<Tray, Box<dyn std::error::Error>> {
        let show = MenuItem::new(tr("Открыть"), true, None);
        let auto_item = CheckMenuItem::new(tr("Авто-переключение"), true, auto_on, None);
        let quit = MenuItem::new(tr("Выход"), true, None);
        let menu = Menu::new();
        menu.append(&show)?;
        menu.append(&auto_item)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit)?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("MOUSE SMART POLYRATE")
            .with_icon(badge_icon()?)
            .build()?;

        Ok(Tray {
            icon,
            show_id: show.id().clone(),
            auto_id: auto_item.id().clone(),
            quit_id: quit.id().clone(),
            show_item: show,
            auto_item,
            quit_item: quit,
            last_tooltip: String::new(),
        })
    }

    /// Updates the hover text only when it changes.
    pub fn set_tooltip(&mut self, text: &str) {
        if text != self.last_tooltip {
            let _ = self.icon.set_tooltip(Some(text));
            self.last_tooltip = text.to_string();
        }
    }

    pub fn set_auto_checked(&self, on: bool) {
        self.auto_item.set_checked(on);
    }

    /// Re-applies menu labels after the language changes.
    pub fn refresh_labels(&self) {
        self.show_item.set_text(tr("Открыть"));
        self.auto_item.set_text(tr("Авто-переключение"));
        self.quit_item.set_text(tr("Выход"));
    }
}
