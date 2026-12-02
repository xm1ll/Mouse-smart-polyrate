//! Interface language. The source text is Russian; English comes from a table.
//!
//! `tr("текст")` returns the English text when English is selected and the
//! Russian text otherwise. A text missing from the table stays Russian, so a
//! missing entry never breaks the UI.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::SeqCst);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::SeqCst)
}

/// Translates a literal UI string.
pub fn tr(ru: &'static str) -> &'static str {
    translate(ru, is_english())
}

/// Pure lookup, so tests do not depend on the global language.
pub fn translate(ru: &'static str, english: bool) -> &'static str {
    if !english {
        return ru;
    }
    TABLE.iter().find(|(r, _)| *r == ru).map(|(_, en)| *en).unwrap_or(ru)
}

/// Replaces each `{}` in a translated template with the next argument.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut parts = template.split("{}");
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    for (i, part) in parts.enumerate() {
        out.push_str(args.get(i).copied().unwrap_or("?"));
        out.push_str(part);
    }
    out
}

const TABLE: &[(&str, &str)] = &[
    // Navigation and pages
    ("Главная", "Home"),
    ("Профили", "Profiles"),
    ("Игры", "Games"),
    ("Настройки", "Settings"),
    // Dashboard
    ("Мышь не подключена", "Mouse not connected"),
    ("Частота опроса", "Polling rate"),
    ("Батарея", "Battery"),
    ("нет данных", "no data"),
    ("{}% · заряжается", "{}% · charging"),
    ("Режим", "Mode"),
    ("Авто · включено", "Auto · on"),
    ("Авто · выключено", "Auto · off"),
    ("Состояние: {}", "State: {}"),
    ("Автопереключение: вкл", "Auto-switch: on"),
    ("Автопереключение: выкл", "Auto-switch: off"),
    // Profiles
    ("Удалить", "Delete"),
    ("Сохранить", "Save"),
    ("Профилей пока нет. Добавьте игру на вкладке «Игры».", "No profiles yet. Add a game on the Games tab."),
    // Games
    ("Папки для поиска игр", "Game search folders"),
    ("Добавить папку", "Add folder"),
    ("Добавить exe", "Add exe"),
    ("Выберите игру (.exe)", "Choose a game (.exe)"),
    ("Папка, где лежат игры (каждая подпапка — игра)", "Folder with games (each subfolder is a game)"),
    ("Пока не выбрано. Укажите папку, где установлены игры, например D:\\Games.", "Nothing chosen yet. Pick a folder with games, for example D:\\Games."),
    ("Убрать", "Remove"),
    ("поиск", "search"),
    ("Частота для новых профилей:", "Rate for new profiles:"),
    ("Пересканировать", "Rescan"),
    ("exe не найден", "exe not found"),
    ("В профили", "Add to profiles"),
    ("Запустить", "Launch"),
    // Messages
    ("найдено игр: {}", "games found: {}"),
    ("добавлено: {} (нажмите «Сохранить», чтобы применить)", "added: {} (press Save to apply)"),
    ("{}: исполняемый файл не найден, добавьте вручную", "{}: executable not found, add it manually"),
    ("{} уже в профилях", "{} is already in profiles"),
    ("сохранено: {}", "saved: {}"),
    ("не сохранено: {}", "not saved: {}"),
    ("запущено: {}", "launched: {}"),
    ("не запустилось: {}", "failed to launch: {}"),
    ("конфиг не загружен, используются значения по умолчанию: {}", "config not loaded, using defaults: {}"),
    ("конфиг: {}", "config: {}"),
    // Theme button
    ("Светлая тема", "Light theme"),
    ("Ночная тема", "Night theme"),
    // Tray tooltip
    ("мышь не найдена", "mouse not found"),
    ("батарея {}%", "battery {}%"),
    ("батарея {}% (заряжается)", "battery {}% (charging)"),
    ("батарея —", "battery —"),
    // Settings page
    ("Поведение программы", "App behaviour"),
    ("Язык", "Language"),
    ("Русский", "Русский"),
    ("English", "English"),
    ("Сворачивать в трей при закрытии", "Minimize to tray when closed"),
    ("Запускать свернутым в трей", "Start minimized to tray"),
    ("Добавить в автозапуск Windows", "Start with Windows"),
    ("не удалось изменить автозапуск: {}", "could not change autostart: {}"),
    ("автозапуск включён", "autostart enabled"),
    ("автозапуск выключен", "autostart disabled"),
    // Supported devices
    ("Поддерживаемые мыши", "Supported mice"),
    ("проверено", "verified"),
    ("не проверено", "not verified"),
    ("проводная", "wired"),
    ("1K-ресивер", "1K receiver"),
    ("8K-ресивер", "8K receiver"),
    // Engine status
    ("запуск...", "starting..."),
    ("HID недоступен: {}", "HID unavailable: {}"),
    ("мышь не найдена: {}", "mouse not found: {}"),
    ("не открыть канал мыши: {}", "cannot open mouse channel: {}"),
    ("подключено", "connected"),
    ("переключено на {} Hz", "switched to {} Hz"),
    ("ошибка: {}", "error: {}"),
    ("мышь отключена, переподключаюсь", "mouse disconnected, reconnecting"),
    ("процессы: {}", "processes: {}"),
    ("остановлено", "stopped"),
    ("выход", "exiting"),
    ("игра: {}", "game: {}"),
    ("обычный режим", "normal mode"),
    ("ручной режим", "manual mode"),
    ("мышь отключена", "mouse disconnected"),
    // Tray menu
    ("Открыть", "Open"),
    ("Авто-переключение", "Auto-switch"),
    ("Выход", "Exit"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_is_the_default() {
        assert_eq!(translate("Главная", false), "Главная");
    }

    #[test]
    fn english_comes_from_the_table() {
        assert_eq!(translate("Главная", true), "Home");
        assert_eq!(translate("нет такой строки", true), "нет такой строки");
    }

    #[test]
    fn fill_replaces_placeholders_in_order() {
        assert_eq!(fill("games found: {}", &["12"]), "games found: 12");
        assert_eq!(fill("{} is {}", &["a", "b"]), "a is b");
    }

    #[test]
    fn every_entry_has_text_on_both_sides() {
        for (ru, en) in TABLE {
            assert!(!ru.is_empty() && !en.is_empty(), "empty entry for {ru:?}");
        }
    }
}
