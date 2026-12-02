//! Launcher window (egui): dashboard, profiles, games, and settings.
//! The tray and the device monitor run in the background process (`mouse-smart-polyrate-bg`).

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{self, Color32, RichText};

use crate::autostart;
use crate::discovery::{self, GameEntry, Launch, Source};
use crate::hardware::registry::{self, Connection, Verification};
use crate::engine::Snapshot;
use crate::ipc;
use crate::i18n::{fill, set_english, tr};
use crate::launcher;
use crate::storage::config::{AppProfile, Config, StartupMode};

const OK: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
const BAD: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);

/// Colours of one theme (light or night).
#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    sidebar: Color32,
    card: Color32,
    field: Color32,
    hover: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    on_accent: Color32,
    shadow: Color32,
}

const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xF3, 0xF6, 0xFB),
    sidebar: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    field: Color32::from_rgb(0xEC, 0xF1, 0xF8),
    hover: Color32::from_rgb(0xDD, 0xE7, 0xF7),
    border: Color32::from_rgb(0xE2, 0xE8, 0xF0),
    text: Color32::from_rgb(0x0F, 0x17, 0x2A),
    muted: Color32::from_rgb(0x64, 0x74, 0x8B),
    accent: Color32::from_rgb(0x25, 0x63, 0xEB),
    on_accent: Color32::WHITE,
    shadow: Color32::from_black_alpha(18),
};

const NIGHT: Palette = Palette {
    bg: Color32::from_rgb(0x0F, 0x17, 0x2A),
    sidebar: Color32::from_rgb(0x0B, 0x12, 0x22),
    card: Color32::from_rgb(0x1E, 0x29, 0x3B),
    field: Color32::from_rgb(0x2A, 0x37, 0x4D),
    hover: Color32::from_rgb(0x35, 0x45, 0x62),
    border: Color32::from_rgb(0x2E, 0x3D, 0x57),
    text: Color32::from_rgb(0xE2, 0xE8, 0xF0),
    muted: Color32::from_rgb(0x94, 0xA3, 0xB8),
    accent: Color32::from_rgb(0x60, 0xA5, 0xFA),
    on_accent: Color32::from_rgb(0x0B, 0x12, 0x22),
    shadow: Color32::TRANSPARENT,
};

fn palette(dark: bool) -> Palette {
    if dark { NIGHT } else { LIGHT }
}

/// Settings folder of the previous name. Copied once into the new folder, if the new one is missing.
pub fn migrate_legacy_dir() {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let old_dir = base.join("LamzuSmartRate");
    let new_dir = base.join("MouseSmartPolyRate");
    if new_dir.exists() || !old_dir.exists() {
        return;
    }
    let _ = fs::create_dir_all(&new_dir);
    for name in ["config.toml", "theme.txt"] {
        let _ = fs::copy(old_dir.join(name), new_dir.join(name));
    }
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MouseSmartPolyRate").join("config.toml")
}

fn theme_path() -> PathBuf {
    config_path().with_file_name("theme.txt")
}

fn load_dark() -> bool {
    fs::read_to_string(theme_path()).map(|t| t.trim() == "dark").unwrap_or(false)
}

fn store_dark(dark: bool) {
    let path = theme_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(path, if dark { "dark" } else { "light" });
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Dashboard,
    Profiles,
    Games,
    Settings,
}

pub struct LauncherApp {
    config: Config,
    config_path: PathBuf,
    snap: Snapshot,
    page: Page,
    games: Vec<GameEntry>,
    filter: String,
    new_profile_rate: u32,
    message: String,
    dark: bool,
    autostart_on: bool,
    exe_path: PathBuf,
}

fn apply_theme(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.field;
    v.window_stroke = egui::Stroke::new(1.0, p.border);
    v.selection.bg_fill = p.accent;
    v.selection.stroke = egui::Stroke::new(1.0, p.on_accent);
    v.hyperlink_color = p.accent;
    // Every label without an explicit colour uses the theme's text colour.
    v.override_text_color = Some(p.text);
    let radius = egui::CornerRadius::same(10);
    let states = [
        (&mut v.widgets.noninteractive, p.card, p.border),
        (&mut v.widgets.inactive, p.field, p.border),
        (&mut v.widgets.hovered, p.hover, p.accent),
        (&mut v.widgets.active, p.accent, p.accent),
    ];
    for (w, fill, stroke) in states {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = egui::Stroke::new(1.0, stroke);
        w.corner_radius = radius;
        w.fg_stroke.color = p.text;
    }
    // egui draws `.strong()` text with the active widget's text colour, so keep it at the
    // theme text colour. Buttons that sit on the accent colour set their own text colour.
    v.widgets.active.fg_stroke.color = p.text;
    ctx.set_visuals(v);

    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(12.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.interact_size.y = 32.0;
    ctx.set_global_style(style);
}

/// Small round theme button: sun in the night theme, moon in the light theme.
/// Returns true when clicked.
fn theme_button(ui: &mut egui::Ui, p: Palette, dark: bool) -> bool {
    let size = 40.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hover = if dark { tr("Светлая тема") } else { tr("Ночная тема") };
    let response = response.on_hover_text(hover);
    let painter = ui.painter_at(rect);
    let c = rect.center();
    let r = size / 2.0;

    let fill = if response.hovered() { p.hover } else { p.card };
    painter.circle_filled(c, r, fill);
    painter.circle_stroke(c, r - 0.5, egui::Stroke::new(1.0, p.border));

    if dark {
        // Night theme is on: show the sun, which switches back to the light theme.
        let sun = Color32::from_rgb(0xFA, 0xCC, 0x15);
        painter.circle_filled(c, 6.5, sun);
        for i in 0..8 {
            let a = std::f32::consts::TAU * i as f32 / 8.0;
            let dir = egui::vec2(a.cos(), a.sin());
            painter.line_segment([c + dir * 9.0, c + dir * 12.0], egui::Stroke::new(2.0, sun));
        }
    } else {
        // Light theme is on: show the moon, which switches to the night theme.
        let moon = Color32::from_rgb(0x1E, 0x3A, 0x8A);
        painter.circle_filled(c, 9.0, moon);
        painter.circle_filled(c + egui::vec2(4.0, -3.0), 8.0, fill);
    }

    response.clicked()
}

/// RU / EN switch. Returns the language the user picked, if it changed.
fn language_switch(ui: &mut egui::Ui, p: Palette, english: bool) -> Option<bool> {
    let mut choice = None;
    egui::Frame::new()
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(20))
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (label, is_en) in [("RU", false), ("EN", true)] {
                    let selected = english == is_en;
                    let (fill, color) = if selected {
                        (p.accent, p.on_accent)
                    } else {
                        (Color32::TRANSPARENT, p.muted)
                    };
                    let button = egui::Button::new(RichText::new(label).strong().color(color))
                        .fill(fill)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(egui::CornerRadius::same(16))
                        .min_size(egui::vec2(40.0, 28.0));
                    if ui.add(button).clicked() && !selected {
                        choice = Some(is_en);
                    }
                }
            });
        });
    choice
}

fn card(ui: &mut egui::Ui, p: Palette, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::same(18))
        .shadow(egui::Shadow { offset: [0, 3], blur: 12, spread: 0, color: p.shadow })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn primary_button(p: Palette, text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_owned()).color(p.on_accent).strong())
        .fill(p.accent)
        .stroke(egui::Stroke::NONE)
}

fn muted(p: Palette, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(p.muted)
}

fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 5.0, color);
}

impl LauncherApp {
    pub fn new() -> Self {
        let path = config_path();
        let (config, load_err) = Config::load_or_default(&path);
        set_english(config.general.language == "en");
        let message = match load_err {
            Some(err) => fill(tr("конфиг не загружен, используются значения по умолчанию: {}"), &[&err.to_string()]),
            None => fill(tr("конфиг: {}"), &[&path.display().to_string()]),
        };
        let folders: Vec<PathBuf> = config.general.scan_folders.iter().map(PathBuf::from).collect();
        Self {
            config,
            config_path: path,
            snap: ipc::read_snapshot().unwrap_or_else(background_missing),
            page: Page::Dashboard,
            games: discovery::scan_all(&folders),
            filter: String::new(),
            new_profile_rate: 8000,
            message,
            dark: load_dark(),
            autostart_on: autostart::is_enabled(),
            exe_path: background_exe(),
        }
    }

    fn save(&mut self) {
        let result = self.config.validate().map_err(|e| e.to_string()).and_then(|_| {
            let text = self.config.to_toml_string().map_err(|e| e.to_string())?;
            if let Some(dir) = self.config_path.parent() {
                fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            fs::write(&self.config_path, text).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => {
                self.message = fill(tr("сохранено: {}"), &[&self.config_path.display().to_string()]);
            }
            Err(err) => self.message = fill(tr("не сохранено: {}"), &[&err]),
        }
    }

    fn set_language(&mut self, english: bool) {
        set_english(english);
        self.config.general.language = if english { "en".into() } else { "ru".into() };
        self.save();
    }

    fn user_folders(&self) -> Vec<PathBuf> {
        self.config.general.scan_folders.iter().map(PathBuf::from).collect()
    }

    fn rescan(&mut self) {
        self.games = discovery::scan_all(&self.user_folders());
        self.message = fill(tr("найдено игр: {}"), &[&self.games.len().to_string()]);
    }

    fn add_game(&mut self, game: &GameEntry) {
        let Some(exe) = game.executable.clone() else {
            self.message = fill(tr("{}: исполняемый файл не найден, добавьте вручную"), &[&game.name]);
            return;
        };
        if self.config.profiles.iter().any(|p| p.executable.eq_ignore_ascii_case(&exe)) {
            self.message = fill(tr("{} уже в профилях"), &[&exe]);
            return;
        }
        self.config.profiles.push(AppProfile {
            name: game.name.clone(),
            executable: exe,
            polling_rate: self.new_profile_rate,
            enabled: true,
            priority: 100,
        });
        self.message = fill(tr("добавлено: {} (нажмите «Сохранить», чтобы применить)"), &[&game.name]);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let p = palette(self.dark);
        ui.label(RichText::new("MOUSE SMART").size(20.0).strong().color(p.accent));
        ui.label(RichText::new("POLYRATE").size(13.0).strong().color(p.muted));
        ui.add_space(18.0);
        let pages = [
            (Page::Dashboard, tr("Главная")),
            (Page::Profiles, tr("Профили")),
            (Page::Games, tr("Игры")),
            (Page::Settings, tr("Настройки")),
        ];
        for (page, label) in pages {
            let selected = self.page == page;
            let (fill, color) = if selected { (p.accent, p.on_accent) } else { (Color32::TRANSPARENT, p.text) };
            let button = egui::Button::new(RichText::new(label).size(15.0).color(color).strong())
                .fill(fill)
                .stroke(egui::Stroke::NONE)
                .corner_radius(egui::CornerRadius::same(10));
            if ui.add_sized([ui.available_width(), 40.0], button).clicked() {
                self.page = page;
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            // Leave room at the bottom for the corner buttons (theme and language).
            ui.add_space(60.0);
            let auto = self.snap.auto;
            ui.horizontal(|ui| {
                dot(ui, if auto { OK } else { p.muted });
                let text = if auto { tr("Автопереключение: вкл") } else { tr("Автопереключение: выкл") };
                ui.label(muted(p, text).small());
            });
        });
    }

    fn page_header(&self, ui: &mut egui::Ui, title: &str) {
        let p = palette(self.dark);
        ui.label(RichText::new(title).size(26.0).strong().color(p.text));
        ui.label(muted(p, &self.message).small());
        ui.add_space(8.0);
    }

    fn dashboard(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let p = palette(self.dark);
        ui.columns(2, |cols| {
            card(&mut cols[0], p, |ui| {
                ui.horizontal(|ui| {
                    dot(ui, if snap.connected { OK } else { BAD });
                    let title = if snap.connected { snap.model.as_str() } else { tr("Мышь не подключена") };
                    ui.label(RichText::new(title).strong());
                });
                ui.add_space(6.0);
                let rate = snap.rate.map(|hz| format!("{hz} Hz")).unwrap_or_else(|| "— Hz".into());
                ui.label(RichText::new(rate).size(44.0).strong().color(p.accent));
                ui.label(muted(p, tr("Частота опроса")));
            });
            card(&mut cols[1], p, |ui| {
                ui.label(RichText::new(tr("Батарея")).strong());
                ui.add_space(6.0);
                match snap.battery {
                    Some(b) => {
                        let frac = f32::from(b.percent) / 100.0;
                        let text = if b.charging {
                            fill(tr("{}% · заряжается"), &[&b.percent.to_string()])
                        } else {
                            format!("{}%", b.percent)
                        };
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .text(RichText::new(text).color(p.on_accent))
                                .fill(p.accent)
                                .corner_radius(egui::CornerRadius::same(8))
                                .desired_height(26.0)
                                .desired_width(ui.available_width()),
                        );
                    }
                    None => {
                        ui.label(muted(p, tr("нет данных")));
                    }
                }
            });
        });

        ui.add_space(6.0);
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                let auto = self.snap.auto;
                ui.label(RichText::new(tr("Режим")).strong());
                let clicked = if auto {
                    ui.add(primary_button(p, tr("Авто · включено"))).clicked()
                } else {
                    ui.button(tr("Авто · выключено")).clicked()
                };
                if clicked {
                    self.set_auto(!auto);
                }
            });
            ui.add_space(4.0);
            ui.label(fill(tr("Состояние: {}"), &[&snap.state]));
            ui.label(muted(p, &snap.message).small());
        });
    }

    fn profiles(&mut self, ui: &mut egui::Ui) {
        let p = palette(self.dark);
        let mut remove: Option<usize> = None;
        for (i, profile) in self.config.profiles.iter_mut().enumerate() {
            card(ui, p, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut profile.enabled, "");
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&profile.name).strong());
                        ui.label(muted(p, &profile.executable).small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new(tr("Удалить")).color(BAD)).clicked() {
                            remove = Some(i);
                        }
                        ui.add(egui::DragValue::new(&mut profile.polling_rate).range(1..=8000).suffix(" Hz"));
                    });
                });
            });
            ui.add_space(2.0);
        }
        if let Some(i) = remove {
            self.config.profiles.remove(i);
        }
        if self.config.profiles.is_empty() {
            ui.label(muted(p, tr("Профилей пока нет. Добавьте игру на вкладке «Игры».")));
        }
        ui.add_space(8.0);
        if ui.add(primary_button(p, tr("Сохранить"))).clicked() {
            self.save();
        }
    }

    fn games(&mut self, ui: &mut egui::Ui) {
        let p = palette(self.dark);

        // Folders the user chose for game search.
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Папки для поиска игр")).strong().color(p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(primary_button(p, tr("Добавить папку"))).clicked() {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_title(tr("Папка, где лежат игры (каждая подпапка — игра)"))
                            .pick_folder()
                        {
                            let text = folder.to_string_lossy().into_owned();
                            if !self.config.general.scan_folders.contains(&text) {
                                self.config.general.scan_folders.push(text);
                                self.save();
                                self.rescan();
                            }
                        }
                    }
                });
            });
            if self.config.general.scan_folders.is_empty() {
                ui.label(muted(
                    p,
                    tr("Пока не выбрано. Укажите папку, где установлены игры, например D:\\Games."),
                ));
            }
            let mut remove: Option<usize> = None;
            for (i, folder) in self.config.general.scan_folders.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(folder);
                    if ui.button(tr("Убрать")).clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                self.config.general.scan_folders.remove(i);
                self.save();
                self.rescan();
            }
        });
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(tr("поиск")).desired_width(240.0));
            ui.label(muted(p, tr("Частота для новых профилей:")));
            ui.add(egui::DragValue::new(&mut self.new_profile_rate).range(1..=8000).suffix(" Hz"));
            if ui.add(primary_button(p, tr("Пересканировать"))).clicked() {
                self.rescan();
            }
            if ui.add(primary_button(p, tr("Добавить exe"))).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(tr("Выберите игру (.exe)"))
                    .add_filter("exe", &["exe"])
                    .pick_file()
                {
                    let entry = GameEntry {
                        name: path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                        source: Source::Folder,
                        executable: path.file_name().map(|n| n.to_string_lossy().into_owned()),
                        install_dir: path.parent().map(|d| d.to_path_buf()).unwrap_or_default(),
                        launch: Launch::Exe(path.clone()),
                    };
                    self.add_game(&entry);
                    self.save();
                }
            }
        });
        ui.add_space(6.0);

        let filter = self.filter.to_lowercase();
        let visible: Vec<GameEntry> = self
            .games
            .iter()
            .filter(|g| filter.is_empty() || g.name.to_lowercase().contains(&filter))
            .cloned()
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for game in &visible {
                card(ui, p, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&game.name).strong());
                            let exe = game.executable.clone().unwrap_or_else(|| tr("exe не найден").into());
                            ui.label(muted(p, format!("{:?} · {}", game.source, exe)).small());
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(primary_button(p, tr("В профили"))).clicked() {
                                self.add_game(game);
                            }
                            if ui.button(tr("Запустить")).clicked() {
                                self.message = match launcher::launch(game) {
                                    Ok(()) => fill(tr("запущено: {}"), &[&game.name]),
                                    Err(err) => fill(tr("не запустилось: {}"), &[&err.to_string()]),
                                };
                            }
                        });
                    });
                });
                ui.add_space(2.0);
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let p = palette(self.dark);
        card(ui, p, |ui| {
            ui.label(RichText::new(tr("Язык")).strong());
            ui.add_space(4.0);
            let english = self.config.general.language == "en";
            ui.horizontal(|ui| {
                if ui.selectable_label(!english, tr("Русский")).clicked() && english {
                    self.set_language(false);
                }
                if ui.selectable_label(english, tr("English")).clicked() && !english {
                    self.set_language(true);
                }
            });
        });
        ui.add_space(8.0);

        card(ui, p, |ui| {
            ui.label(RichText::new(tr("Поведение программы")).strong());
            ui.add_space(4.0);
            if ui.checkbox(&mut self.config.general.start_minimized, tr("Запускать свернутым в трей")).changed() {
                self.save();
            }
            if ui.checkbox(&mut self.autostart_on, tr("Добавить в автозапуск Windows")).changed() {
                let on = self.autostart_on;
                self.message = match autostart::set_enabled(on, &self.exe_path) {
                    Ok(()) => {
                        if on { tr("автозапуск включён").into() } else { tr("автозапуск выключен").into() }
                    }
                    Err(err) => {
                        self.autostart_on = !on;
                        fill(tr("не удалось изменить автозапуск: {}"), &[&err.to_string()])
                    }
                };
            }
        });
    }
}

impl LauncherApp {
    /// Lists the mouse models the app supports, and whether each was tested on hardware.
    fn supported_devices(&self, ui: &mut egui::Ui) {
        let p = palette(self.dark);
        card(ui, p, |ui| {
            ui.label(RichText::new(tr("Поддерживаемые мыши")).strong());
            ui.add_space(4.0);
            for model in registry::SUPPORTED {
                ui.horizontal(|ui| {
                    ui.label(model.name);
                    let connection = match model.connection {
                        Connection::Wired => tr("проводная"),
                        Connection::Receiver1k => tr("1K-ресивер"),
                        Connection::Receiver8k => tr("8K-ресивер"),
                    };
                    ui.label(muted(p, connection).small());
                    let (status, color) = match model.verification {
                        Verification::Verified => (tr("проверено"), OK),
                        Verification::Unverified => (tr("не проверено"), p.muted),
                    };
                    ui.label(RichText::new(status).small().color(color));
                });
            }
        });
    }
}

/// Path of the background process, next to this window's executable.
fn background_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("mouse-smart-polyrate-bg.exe")))
        .unwrap_or_else(|| PathBuf::from("mouse-smart-polyrate-bg.exe"))
}

/// Shown when the background process is not running or its status is stale.
fn background_missing() -> Snapshot {
    Snapshot {
        message: tr("фоновый процесс не запущен").into(),
        ..Snapshot::default()
    }
}

impl LauncherApp {
    /// Turns automatic switching on or off. The background process picks the change up from the config.
    fn set_auto(&mut self, on: bool) {
        self.config.general.startup_mode = if on { StartupMode::Auto } else { StartupMode::Manual };
        self.save();
        self.snap.auto = on;
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Status comes from the background process; without a fresh status it is not running.
        self.snap = ipc::read_snapshot().unwrap_or_else(background_missing);
        let snap = self.snap.clone();

        // Redraw once a second: enough for the tray tooltip and the status line, and cheaper
        // than a faster refresh.
        ctx.request_repaint_after(Duration::from_millis(1000));

        let p = palette(self.dark);

        egui::Panel::left("nav")
            .exact_size(210.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ui, |ui| self.sidebar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::symmetric(28, 22)))
            .show(ui, |ui| {
                let title = match self.page {
                    Page::Dashboard => tr("Главная"),
                    Page::Profiles => tr("Профили"),
                    Page::Games => tr("Игры"),
                    Page::Settings => tr("Настройки"),
                };
                self.page_header(ui, title);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.page {
                    Page::Dashboard => self.dashboard(ui, &snap),
                    Page::Profiles => self.profiles(ui),
                    Page::Games => self.games(ui),
                    Page::Settings => {
                        self.settings(ui);
                        ui.add_space(8.0);
                        self.supported_devices(ui);
                    }
                });
            });

        // Corner buttons in the bottom-left: theme and language, drawn above everything else.
        let mut theme_clicked = false;
        let mut language_choice = None;
        let english = self.config.general.language == "en";
        egui::Area::new(egui::Id::unique("corner_buttons"))
            .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(20.0, -16.0))
            .order(egui::Order::Foreground)
            .show(&ctx, |ui| {
                ui.horizontal(|ui| {
                    if theme_button(ui, p, self.dark) {
                        theme_clicked = true;
                    }
                    ui.add_space(6.0);
                    language_choice = language_switch(ui, p, english);
                });
            });
        if theme_clicked {
            self.dark = !self.dark;
            store_dark(self.dark);
            // Apply now, so no frame mixes old colours with new ones.
            apply_theme(&ctx, self.dark);
            ctx.request_repaint();
        }
        if let Some(to_english) = language_choice {
            self.set_language(to_english);
        }
    }

}

/// Opens the window.
pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MOUSE SMART POLYRATE")
            .with_inner_size([980.0, 640.0])
            .with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "MOUSE SMART POLYRATE",
        options,
        Box::new(|cc| {
            let app = LauncherApp::new();
            apply_theme(&cc.egui_ctx, app.dark);
            Ok(Box::new(app))
        }),
    )
}
