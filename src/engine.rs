//! Background monitor for the GUI and tray.
//!
//! One thread owns the mouse. It keeps the rate and battery up to date for
//! display, and runs the automatic controller when auto mode is on.
//! Built with the default `hid` feature.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::core::{ApplicationState, PollingController, SysinfoSource, TickOutcome};
use crate::core::sink::MouseLink;
use crate::hardware::beast_x4k::Beast4kDevice;
use crate::hardware::detect::{find_beast_channels, find_config_channel};
use crate::hardware::device::Battery;
use crate::hardware::hid_transport::{HidTransport, Report4Hid};
use crate::hardware::{hid_transport, registry, LamzuDevice};
use crate::i18n::{fill, tr};
use crate::storage::Config;


const RECONNECT_EVERY: Duration = Duration::from_secs(3);
const RATE_EVERY: Duration = Duration::from_secs(2);
const BATTERY_EVERY: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub connected: bool,
    pub model: String,
    pub rate: Option<u32>,
    pub battery: Option<Battery>,
    /// Human-readable state of the automatic controller.
    pub state: String,
    /// Last event or error, for the status line.
    pub message: String,
    /// Automatic switching is on.
    pub auto: bool,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            connected: false,
            model: String::new(),
            rate: None,
            battery: None,
            state: tr("остановлено").into(),
            message: tr("ищу мышь...").into(),
            auto: false,
        }
    }
}

pub fn state_label(state: &ApplicationState) -> String {
    match state {
        ApplicationState::Gaming(name) => fill(tr("игра: {}"), &[name]),
        ApplicationState::Normal => tr("обычный режим").into(),
        ApplicationState::Manual => tr("ручной режим").into(),
        ApplicationState::DeviceDisconnected => tr("мышь отключена").into(),
        ApplicationState::Error(e) => fill(tr("ошибка: {}"), &[e]),
    }
}

pub struct Engine {
    snapshot: Arc<Mutex<Snapshot>>,
    auto: Arc<AtomicBool>,
    config_tx: Sender<Config>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(config: Config, auto: bool) -> Engine {
        let snapshot = Arc::new(Mutex::new(Snapshot::default()));
        let auto = Arc::new(AtomicBool::new(auto));
        let stop = Arc::new(AtomicBool::new(false));
        let (config_tx, config_rx) = mpsc::channel();
        let handle = {
            let snapshot = Arc::clone(&snapshot);
            let auto = Arc::clone(&auto);
            let stop = Arc::clone(&stop);
            thread::spawn(move || monitor(config, config_rx, auto, stop, snapshot))
        };
        Engine { snapshot, auto, config_tx, stop, handle: Some(handle) }
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut snap = self.snapshot.lock().map(|s| s.clone()).unwrap_or_default();
        snap.auto = self.auto();
        snap
    }

    pub fn auto(&self) -> bool {
        self.auto.load(Ordering::SeqCst)
    }

    pub fn set_auto(&self, on: bool) {
        self.auto.store(on, Ordering::SeqCst);
    }

    pub fn update_config(&self, config: Config) {
        let _ = self.config_tx.send(config);
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn update(snapshot: &Mutex<Snapshot>, f: impl FnOnce(&mut Snapshot)) {
    if let Ok(mut s) = snapshot.lock() {
        f(&mut s);
    }
}

fn sleep_checked(total: Duration, stop: &AtomicBool) {
    let mut waited = Duration::ZERO;
    while waited < total && !stop.load(Ordering::SeqCst) {
        let step = Duration::from_millis(50).min(total - waited);
        thread::sleep(step);
        waited += step;
    }
}

/// Opens the mouse: a CompX-protocol mouse first, then a Beast X 4K. Returns the link and its name.
fn connect() -> Result<(Box<dyn MouseLink>, String), String> {
    let api = hidapi::HidApi::new().map_err(|e| fill(tr("HID недоступен: {}"), &[&e.to_string()]))?;
    let candidates = hid_transport::list(&api);

    let compx = find_config_channel(&candidates);
    if let Ok((channel, model)) = &compx {
        let transport = HidTransport::open(&api, &channel.path).map_err(|e| e.to_string())?;
        let link: Box<dyn MouseLink> = Box::new(LamzuDevice::new(transport, model.family));
        return Ok((link, model.name.to_string()));
    }

    // Beast X 4K: the report-4 interface is not known in advance, so try each one that
    // answers a read. Writes stay off unless the model is verified in the registry.
    for channel in find_beast_channels(&candidates) {
        let Ok(transport) = Report4Hid::open(&api, &channel.path) else { continue };
        let Some(model) = registry::find(channel.vendor_id, channel.product_id) else { continue };
        let mut device = Beast4kDevice::new(transport, model.verification == registry::Verification::Verified);
        if device.read_polling_rate().is_ok() {
            let link: Box<dyn MouseLink> = Box::new(device);
            return Ok((link, model.name.to_string()));
        }
    }

    Err(match compx {
        Err(err) => err.to_string(),
        Ok(_) => String::from("мышь не найдена"),
    })
}

fn monitor(
    config: Config,
    config_rx: Receiver<Config>,
    auto: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    snapshot: Arc<Mutex<Snapshot>>,
) {
    let mut config = config;
    let interval = Duration::from_millis(config.general.check_interval_ms);

    'connection: while !stop.load(Ordering::SeqCst) {
        let (device, model) = match connect() {
            Ok(found) => found,
            Err(err) => {
                update(&snapshot, |s| {
                    s.connected = false;
                    s.message = fill(tr("мышь не найдена: {}"), &[&err]);
                    s.rate = None;
                    s.battery = None;
                });
                sleep_checked(RECONNECT_EVERY, &stop);
                continue;
            }
        };
        let processes = match SysinfoSource::new() {
            Ok(p) => p,
            Err(err) => {
                update(&snapshot, |s| s.message = err.to_string());
                sleep_checked(RECONNECT_EVERY, &stop);
                continue;
            }
        };
        let mut controller = PollingController::new(config.clone(), processes, device);
        update(&snapshot, |s| {
            s.connected = true;
            s.model = model.clone();
            s.message = tr("подключено").into();
        });

        let mut last_rate = Instant::now() - RATE_EVERY;
        let mut last_battery = Instant::now() - BATTERY_EVERY;

        while !stop.load(Ordering::SeqCst) {
            while let Ok(new_config) = config_rx.try_recv() {
                config = new_config.clone();
                controller.set_config(new_config);
            }

            if auto.load(Ordering::SeqCst) {
                match controller.tick() {
                    TickOutcome::Switched { to, .. } => update(&snapshot, |s| {
                        s.rate = Some(to);
                        s.message = fill(tr("переключено на {} Hz"), &[&to.to_string()]);
                    }),
                    TickOutcome::Failed(reason) => {
                        update(&snapshot, |s| s.message = fill(tr("ошибка: {}"), &[&reason]))
                    }
                    TickOutcome::Disconnected => {
                        update(&snapshot, |s| {
                            s.connected = false;
                            s.message = tr("мышь отключена, переподключаюсь").into();
                        });
                        continue 'connection;
                    }
                    TickOutcome::ProcessListFailed(err) => {
                        update(&snapshot, |s| s.message = fill(tr("процессы: {}"), &[&err.to_string()]))
                    }
                    TickOutcome::NoChange => {}
                }
                let state = state_label(controller.state());
                update(&snapshot, |s| s.state = state);
            } else {
                update(&snapshot, |s| s.state = tr("остановлено").into());
            }

            if last_rate.elapsed() >= RATE_EVERY {
                last_rate = Instant::now();
                match controller.sink_mut().read_rate() {
                    Ok(hz) => update(&snapshot, |s| s.rate = Some(hz)),
                    Err(_) => {
                        update(&snapshot, |s| s.connected = false);
                        continue 'connection;
                    }
                }
            }
            if last_battery.elapsed() >= BATTERY_EVERY {
                last_battery = Instant::now();
                if let Some(b) = controller.sink_mut().read_battery() {
                    update(&snapshot, |s| s.battery = Some(b));
                }
            }

            sleep_checked(interval, &stop);
        }
    }

    update(&snapshot, |s| {
        s.connected = false;
        s.state = tr("остановлено").into();
        s.message = tr("выход").into();
    });
}
