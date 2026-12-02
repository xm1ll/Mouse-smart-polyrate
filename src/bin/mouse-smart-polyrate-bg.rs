//! Background process: tray icon, device monitor, and automatic switching.
//!
//! It stays in the tray and uses little memory. The launcher window is a separate
//! process that starts when the user opens it from the tray, and exits when closed.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("the background process runs on Windows only");
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[repr(C)]
    pub struct Msg {
        pub hwnd: *mut c_void,
        pub message: u32,
        pub wparam: usize,
        pub lparam: isize,
        pub time: u32,
        pub pt_x: i32,
        pub pt_y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn PeekMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
        pub fn TranslateMessage(msg: *const Msg) -> i32;
        pub fn DispatchMessageW(msg: *const Msg) -> isize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateMutexW(attributes: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
        pub fn GetLastError() -> u32;
    }

    const PM_REMOVE: u32 = 1;
    const ERROR_ALREADY_EXISTS: u32 = 183;

    /// The tray icon needs its thread's window messages pumped, or menus and clicks never arrive.
    pub fn pump_messages() {
        // SAFETY: plain Win32 calls with a valid, zeroed MSG buffer on this thread.
        unsafe {
            let mut msg: Msg = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// True if this is the only running background process. The mutex handle is
    /// intentionally kept open for the life of the process.
    pub fn claim_single_instance() -> bool {
        let name: Vec<u16> = "Local\\MouseSmartPolyRateBackground\0".encode_utf16().collect();
        // SAFETY: `name` is a valid NUL-terminated UTF-16 string that outlives the call.
        unsafe {
            let _handle = CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr());
            GetLastError() != ERROR_ALREADY_EXISTS
        }
    }
}

#[cfg(windows)]
fn run() {
    mouse_smart_polyrate::gui::migrate_legacy_dir();
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command};
    use std::time::{Duration, Instant, SystemTime};

    use mouse_smart_polyrate::engine::{Engine, Snapshot};
    use mouse_smart_polyrate::gui::config_path;
    use mouse_smart_polyrate::i18n::{self, fill, tr};
    use mouse_smart_polyrate::ipc;
    use mouse_smart_polyrate::storage::config::{Config, StartupMode};
    use mouse_smart_polyrate::tray::Tray;
    use tray_icon::menu::MenuEvent;
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

    fn sibling(name: &str) -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join(name)))
            .unwrap_or_else(|| PathBuf::from(name))
    }

    /// Starts the launcher window unless one is already running.
    fn open_gui(gui: &mut Option<Child>) {
        if let Some(child) = gui.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                return;
            }
        }
        *gui = Command::new(sibling("mouse-smart-polyrate-gui.exe")).spawn().ok();
    }

    fn mtime(path: &Path) -> Option<SystemTime> {
        std::fs::metadata(path).ok()?.modified().ok()
    }

    fn tooltip(snap: &Snapshot) -> String {
        let name = if snap.model.is_empty() { tr("мышь не найдена").to_string() } else { snap.model.clone() };
        let rate = snap.rate.map(|hz| format!("{hz} Hz")).unwrap_or_else(|| "— Hz".into());
        let battery = match snap.battery {
            Some(b) if b.charging => fill(tr("батарея {}% (заряжается)"), &[&b.percent.to_string()]),
            Some(b) => fill(tr("батарея {}%"), &[&b.percent.to_string()]),
            None => tr("батарея —").into(),
        };
        format!("MOUSE SMART POLYRATE\n{name}\n{rate} · {battery}")
    }

    if !win::claim_single_instance() {
        return;
    }

    let path = config_path();
    let (mut config, _load_err) = Config::load_or_default(&path);
    i18n::set_english(config.general.language == "en");
    let mut last_mtime = mtime(&path);

    let mut engine = Engine::start(config.clone(), config.general.startup_mode == StartupMode::Auto);
    let mut tray = Tray::new(engine.auto()).ok();
    let mut gui: Option<Child> = None;
    if !(config.general.start_minimized || std::env::args().any(|a| a == "--minimized")) {
        open_gui(&mut gui);
    }

    let mut last_config_check = Instant::now();
    let mut last_status = Instant::now() - Duration::from_secs(1);

    loop {
        win::pump_messages();

        let mut quit = false;
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            let Some(t) = tray.as_ref() else { break };
            if event.id == t.show_id {
                open_gui(&mut gui);
            } else if event.id == t.auto_id {
                let on = !engine.auto();
                config.general.startup_mode = if on { StartupMode::Auto } else { StartupMode::Manual };
                if let Ok(text) = config.to_toml_string() {
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(&path, text);
                }
                engine.set_auto(on);
                t.set_auto_checked(on);
            } else if event.id == t.quit_id {
                quit = true;
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_gui(&mut gui);
            }
        }
        if quit {
            break;
        }

        // Pick up changes the window (or the user, by hand) made to config.toml.
        if last_config_check.elapsed() >= Duration::from_millis(500) {
            last_config_check = Instant::now();
            let now = mtime(&path);
            if now != last_mtime {
                last_mtime = now;
                let (new_config, err) = Config::load_or_default(&path);
                if err.is_none() {
                    config = new_config;
                    i18n::set_english(config.general.language == "en");
                    engine.update_config(config.clone());
                    let auto = config.general.startup_mode == StartupMode::Auto;
                    engine.set_auto(auto);
                    if let Some(t) = tray.as_ref() {
                        t.refresh_labels();
                        t.set_auto_checked(auto);
                    }
                }
            }
        }

        // Publish the status for the window and refresh the tray tooltip, about once a second.
        if last_status.elapsed() >= Duration::from_secs(1) {
            last_status = Instant::now();
            let snap = engine.snapshot();
            let _ = ipc::write_snapshot(&snap);
            if let Some(t) = tray.as_mut() {
                t.set_tooltip(&tooltip(&snap));
            }
        }

        std::thread::sleep(Duration::from_millis(30));
    }

    engine.shutdown();
    if let Some(mut child) = gui.take() {
        let _ = child.kill();
    }
    let _ = std::fs::remove_file(ipc::status_path());
}
