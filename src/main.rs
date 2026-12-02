//! MOUSE SMART POLYRATE command-line entry point.
//!
//! Only the read-only `probe` command exists for now. It finds the Lamzu
//! config channel and prints the current polling rate. It never writes.

use std::process::ExitCode;

fn main() -> ExitCode {
    let command = std::env::args().nth(1).unwrap_or_else(|| "probe".into());
    match command.as_str() {
        "probe" => probe(),
        "set-test" => set_test(),
        #[cfg(not(feature = "hid"))]
        "gui" => {
            eprintln!("the launcher needs the HID backend: cargo run --features hid -- gui");
            ExitCode::from(2)
        }
        #[cfg(feature = "hid")]
        "gui" => match mouse_smart_polyrate::gui::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("gui failed: {err}");
                ExitCode::FAILURE
            }
        },
        "games" => {
            let games = mouse_smart_polyrate::discovery::scan_all(&[]);
            println!("{} games found", games.len());
            for g in &games {
                println!(
                    "{:<8} {:<40} exe={:<28} dir={}",
                    format!("{:?}", g.source),
                    g.name,
                    g.executable.as_deref().unwrap_or("-"),
                    g.install_dir.display()
                );
            }
            ExitCode::SUCCESS
        }
        "run" => {
            let path = std::env::args().nth(2).unwrap_or_else(|| "mouse-smart-polyrate.toml".into());
            let seconds = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(60u64);
            run(std::path::Path::new(&path), seconds)
        }
        other => {
            eprintln!("unknown command `{other}`; available: probe, set-test, run <config> [seconds]");
            ExitCode::from(2)
        }
    }
}

/// Changes the rate to 1000 Hz and back to the starting rate. The starting
/// rate is restored even if the change fails. Writes to the mouse.
#[cfg(not(feature = "hid"))]
fn set_test() -> ExitCode {
    eprintln!("set-test needs the HID backend: cargo run --features hid -- set-test");
    ExitCode::from(2)
}

#[cfg(feature = "hid")]
fn set_test() -> ExitCode {
    use mouse_smart_polyrate::hardware::{find_config_channel, hid_transport, LamzuDevice};

    let api = match hidapi::HidApi::new() {
        Ok(api) => api,
        Err(err) => {
            eprintln!("cannot initialise HID: {err}");
            return ExitCode::FAILURE;
        }
    };
    let candidates = hid_transport::list(&api);
    let (channel, model) = match find_config_channel(&candidates) {
        Ok(found) => found,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };
    let transport = match hid_transport::HidTransport::open(&api, &channel.path) {
        Ok(t) => t,
        Err(err) => {
            eprintln!("cannot open config channel: {err}");
            return ExitCode::FAILURE;
        }
    };
    let mut device = LamzuDevice::new(transport, model.family);

    let start = match device.read_polling_rate() {
        Ok(hz) => hz,
        Err(err) => {
            eprintln!("start read failed, nothing changed: {err}");
            return ExitCode::FAILURE;
        }
    };
    println!("start: {start} Hz");

    let test_result = device.set_polling_rate(1000);
    match &test_result {
        Ok(hz) => println!("set 1000 Hz: confirmed {hz} Hz"),
        Err(err) => println!("set 1000 Hz failed: {err}"),
    }
    // Optional hold at the test rate so the user can feel it before the restore.
    let hold = std::env::args().nth(2).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    if test_result.is_ok() && hold > 0 {
        println!("holding 1000 Hz for {hold} s");
        std::thread::sleep(std::time::Duration::from_secs(hold));
    }

    let restore_result = device.set_polling_rate(start);
    match restore_result {
        Ok(hz) => println!("restore {start} Hz: confirmed {hz} Hz"),
        Err(err) => {
            eprintln!("RESTORE FAILED, check the mouse manually: {err}");
            return ExitCode::FAILURE;
        }
    }

    if test_result.is_ok() {
        println!("RESULT: change and restore both verified");
        ExitCode::SUCCESS
    } else {
        println!("RESULT: change failed (mouse was restored)");
        ExitCode::FAILURE
    }
}

/// Runs the automatic controller for `seconds`, writing the mouse as processes
/// start and stop. Prints every switch, failure, and disconnect.
#[cfg(not(feature = "hid"))]
fn run(_config: &std::path::Path, _seconds: u64) -> ExitCode {
    eprintln!("run needs the HID backend: cargo run --features hid -- run <config>");
    ExitCode::from(2)
}

#[cfg(feature = "hid")]
fn run(config_path: &std::path::Path, seconds: u64) -> ExitCode {
    use std::time::{Duration, Instant};
    use mouse_smart_polyrate::core::{PollingController, SysinfoSource, TickOutcome};
    use mouse_smart_polyrate::hardware::{find_config_channel, hid_transport, LamzuDevice};
    use mouse_smart_polyrate::storage::Config;

    let (config, load_err) = Config::load_or_default(config_path);
    if let Some(err) = load_err {
        eprintln!("config not used, running with defaults: {err}");
    }
    let interval = Duration::from_millis(config.general.check_interval_ms);

    let api = match hidapi::HidApi::new() {
        Ok(api) => api,
        Err(err) => {
            eprintln!("cannot initialise HID: {err}");
            return ExitCode::FAILURE;
        }
    };
    let candidates = hid_transport::list(&api);
    let (channel, model) = match find_config_channel(&candidates) {
        Ok(found) => found,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };
    let transport = match hid_transport::HidTransport::open(&api, &channel.path) {
        Ok(t) => t,
        Err(err) => {
            eprintln!("cannot open config channel: {err}");
            return ExitCode::FAILURE;
        }
    };
    let processes = match SysinfoSource::new() {
        Ok(p) => p,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };
    println!("{} connected; running for {seconds} s, check every {} ms", model.name, interval.as_millis());

    let device = LamzuDevice::new(transport, model.family);
    let mut controller = PollingController::new(config, processes, device);
    let end = Instant::now() + Duration::from_secs(seconds);
    let started = Instant::now();
    while Instant::now() < end {
        match controller.tick() {
            TickOutcome::Switched { from, to } => {
                println!("[{:>5.1}s] {:?} -> {to} Hz  state={:?}", started.elapsed().as_secs_f32(), from, controller.state());
            }
            TickOutcome::Failed(reason) => println!("[{:>5.1}s] command failed: {reason}", started.elapsed().as_secs_f32()),
            TickOutcome::Disconnected => println!("[{:>5.1}s] mouse disconnected", started.elapsed().as_secs_f32()),
            TickOutcome::ProcessListFailed(err) => println!("[{:>5.1}s] process list failed: {err}", started.elapsed().as_secs_f32()),
            TickOutcome::NoChange => {}
        }
        std::thread::sleep(interval);
    }
    println!("finished; last confirmed rate: {:?}", controller.applied());
    ExitCode::SUCCESS
}

#[cfg(not(feature = "hid"))]
fn probe() -> ExitCode {
    eprintln!("probe needs the HID backend: cargo run --features hid -- probe");
    ExitCode::from(2)
}

#[cfg(feature = "hid")]
fn probe() -> ExitCode {
    use mouse_smart_polyrate::hardware::{find_config_channel, hid_transport, LamzuDevice};

    let api = match hidapi::HidApi::new() {
        Ok(api) => api,
        Err(err) => {
            eprintln!("cannot initialise HID: {err}");
            return ExitCode::FAILURE;
        }
    };
    let candidates = hid_transport::list(&api);
    let (channel, model) = match find_config_channel(&candidates) {
        Ok(found) => found,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };
    println!("Found {} (PID {:04X}), config channel {}", model.name, channel.product_id, channel.path);

    let transport = match hid_transport::HidTransport::open(&api, &channel.path) {
        Ok(t) => t,
        Err(err) => {
            eprintln!("cannot open config channel: {err}");
            return ExitCode::FAILURE;
        }
    };
    let mut device = LamzuDevice::new(transport, model.family);
    match device.read_polling_rate() {
        Ok(hz) => {
            println!("Polling rate: {hz} Hz");
            match device.read_battery() {
                Ok(b) => println!("Battery: {}% {}", b.percent, if b.charging { "(charging)" } else { "" }),
                Err(err) => println!("Battery: not available ({err})"),
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("read failed: {err}");
            ExitCode::FAILURE
        }
    }
}
