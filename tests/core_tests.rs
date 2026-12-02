use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use mouse_smart_polyrate::core::{
    ApplicationState, OperatingMode, PollingController, ProcessError, ProcessSource, RateError,
    RateSink, TickOutcome,
};
use mouse_smart_polyrate::storage::config::{AppProfile, Config, General, StartupMode};

/// Process source fed from a script: one entry per tick. Once the script
/// runs out, the last entry repeats.
struct ScriptedProcesses {
    script: VecDeque<Result<Vec<String>, ProcessError>>,
    last: Vec<String>,
}

impl ScriptedProcesses {
    fn new(steps: Vec<Vec<&str>>) -> Self {
        Self {
            script: steps
                .into_iter()
                .map(|s| Ok(s.into_iter().map(String::from).collect()))
                .collect(),
            last: Vec::new(),
        }
    }
}

impl ProcessSource for ScriptedProcesses {
    fn running_executables(&mut self) -> Result<Vec<String>, ProcessError> {
        match self.script.pop_front() {
            Some(Ok(list)) => {
                self.last = list.clone();
                Ok(list)
            }
            Some(Err(e)) => Err(e),
            None => Ok(self.last.clone()),
        }
    }
}

/// Mouse simulator shared through Rc so tests can inspect it after the controller owns it.
#[derive(Default)]
struct SinkState {
    current: u32,
    commands: Vec<u32>,
    /// Scripted outcomes for upcoming calls; when empty, the mouse accepts.
    outcomes: VecDeque<Result<(), RateError>>,
}

#[derive(Clone)]
struct FakeMouse(Rc<RefCell<SinkState>>);

impl FakeMouse {
    fn new(current: u32) -> Self {
        Self(Rc::new(RefCell::new(SinkState { current, ..Default::default() })))
    }
    fn commands(&self) -> Vec<u32> {
        self.0.borrow().commands.clone()
    }
    fn current(&self) -> u32 {
        self.0.borrow().current
    }
    fn push_outcome(&self, outcome: Result<(), RateError>) {
        self.0.borrow_mut().outcomes.push_back(outcome);
    }
}

impl RateSink for FakeMouse {
    fn set_rate(&mut self, hertz: u32) -> Result<u32, RateError> {
        let mut s = self.0.borrow_mut();
        s.commands.push(hertz);
        match s.outcomes.pop_front() {
            Some(Err(e)) => Err(e),
            Some(Ok(())) | None => {
                s.current = hertz;
                Ok(hertz)
            }
        }
    }
}

fn config(debounce: u32) -> Config {
    Config {
        general: General {
            enabled: true,
            default_polling_rate: 1000,
            check_interval_ms: 500,
            startup_mode: StartupMode::Auto,
            debounce_ticks: debounce,
            scan_folders: Vec::new(),
            language: "ru".into(),
            close_to_tray: true,
            start_minimized: false,
        },
        profiles: vec![
            AppProfile { name: "CS2".into(), executable: "cs2.exe".into(), polling_rate: 8000, enabled: true, priority: 100 },
            AppProfile { name: "Chrome".into(), executable: "chrome.exe".into(), polling_rate: 1000, enabled: true, priority: 10 },
        ],
    }
}

fn controller(
    cfg: Config,
    steps: Vec<Vec<&str>>,
    mouse: &FakeMouse,
) -> PollingController<ScriptedProcesses, FakeMouse> {
    PollingController::new(cfg, ScriptedProcesses::new(steps), mouse.clone())
}

#[test]
fn no_game_keeps_default_rate_and_sends_nothing_when_already_there() {
    let mouse = FakeMouse::new(1000);
    let mut c = controller(config(1), vec![vec!["explorer.exe"]], &mouse);
    assert_eq!(c.tick(), TickOutcome::Switched { from: None, to: 1000 });
    assert_eq!(c.tick(), TickOutcome::NoChange);
    assert_eq!(c.tick(), TickOutcome::NoChange);
    assert_eq!(mouse.commands(), vec![1000]);
    assert_eq!(c.state(), &ApplicationState::Normal);
}

#[test]
fn game_start_switches_to_its_rate_and_game_close_switches_back() {
    let mouse = FakeMouse::new(1000);
    let mut c = controller(
        config(1),
        vec![vec!["explorer.exe"], vec!["explorer.exe", "cs2.exe"], vec!["explorer.exe"]],
        &mouse,
    );
    c.tick();
    assert_eq!(c.tick(), TickOutcome::Switched { from: Some(1000), to: 8000 });
    assert_eq!(c.state(), &ApplicationState::Gaming("CS2".into()));
    assert_eq!(c.tick(), TickOutcome::Switched { from: Some(8000), to: 1000 });
    assert_eq!(c.state(), &ApplicationState::Normal);
    assert_eq!(mouse.current(), 1000);
}

#[test]
fn debounce_ignores_a_single_tick_flicker() {
    let mouse = FakeMouse::new(1000);
    // cs2 appears for one tick only, debounce is 2.
    let mut c = controller(
        config(2),
        vec![vec![], vec!["cs2.exe"], vec![], vec![], vec![]],
        &mouse,
    );
    for _ in 0..5 {
        c.tick();
    }
    // The one-tick game never reached debounce, so 8000 Hz was never sent.
    assert!(!mouse.commands().contains(&8000));
    assert_eq!(mouse.commands(), vec![1000]);
}

#[test]
fn debounce_switches_after_required_consecutive_ticks() {
    let mouse = FakeMouse::new(1000);
    let mut c = controller(config(3), vec![vec!["cs2.exe"]], &mouse);
    assert_eq!(c.tick(), TickOutcome::NoChange);
    assert_eq!(c.tick(), TickOutcome::NoChange);
    assert_eq!(c.tick(), TickOutcome::Switched { from: None, to: 8000 });
    assert_eq!(mouse.commands(), vec![8000]);
}

#[test]
fn higher_priority_game_wins_when_two_run() {
    let mouse = FakeMouse::new(1000);
    let mut c = controller(config(1), vec![vec!["chrome.exe", "cs2.exe"]], &mouse);
    c.tick();
    assert_eq!(mouse.current(), 8000);
    assert_eq!(c.state(), &ApplicationState::Gaming("CS2".into()));
}

#[test]
fn does_not_resend_when_mouse_already_has_the_rate() {
    let mouse = FakeMouse::new(8000);
    let mut c = controller(config(1), vec![vec!["cs2.exe"]], &mouse);
    assert_eq!(c.tick(), TickOutcome::Switched { from: None, to: 8000 });
    for _ in 0..10 {
        c.tick();
    }
    assert_eq!(mouse.commands(), vec![8000]);
}

#[test]
fn process_list_failure_changes_nothing() {
    let mouse = FakeMouse::new(1000);
    let mut processes = ScriptedProcesses::new(vec![]);
    processes.script.push_back(Err(ProcessError::Listing("denied".into())));
    let mut c = PollingController::new(config(1), processes, mouse.clone());
    assert!(matches!(c.tick(), TickOutcome::ProcessListFailed(_)));
    assert!(mouse.commands().is_empty());
}

#[test]
fn disconnect_sets_state_and_reconnect_reapplies_the_rate() {
    let mouse = FakeMouse::new(1000);
    mouse.push_outcome(Err(RateError::Disconnected));
    let mut c = controller(config(1), vec![vec!["cs2.exe"]], &mouse);
    assert_eq!(c.tick(), TickOutcome::Disconnected);
    assert_eq!(c.state(), &ApplicationState::DeviceDisconnected);
    assert_eq!(c.applied(), None);
    // Mouse is back: the same desired rate is sent again.
    assert_eq!(c.tick(), TickOutcome::Switched { from: None, to: 8000 });
    assert_eq!(c.state(), &ApplicationState::Gaming("CS2".into()));
}

#[test]
fn failed_write_keeps_last_confirmed_rate_and_sets_error() {
    let mouse = FakeMouse::new(1000);
    let mut c = controller(config(1), vec![vec!["explorer.exe"], vec!["cs2.exe"]], &mouse);
    c.tick(); // first tick confirms 1000
    mouse.push_outcome(Err(RateError::Failed("not confirmed".into())));
    assert_eq!(c.tick(), TickOutcome::Failed("not confirmed".into()));
    assert_eq!(c.applied(), Some(1000));
    assert_eq!(c.state(), &ApplicationState::Error("not confirmed".into()));
}

#[test]
fn manual_mode_forces_rate_and_ignores_processes() {
    let mouse = FakeMouse::new(1000);
    let mut c = controller(config(1), vec![vec!["cs2.exe"]], &mouse);
    c.set_mode(OperatingMode::Manual(4000));
    assert_eq!(c.tick(), TickOutcome::Switched { from: None, to: 4000 });
    assert_eq!(c.state(), &ApplicationState::Manual);
    assert_eq!(mouse.current(), 4000);
}

#[test]
fn disabled_config_does_nothing() {
    let mouse = FakeMouse::new(1000);
    let mut cfg = config(1);
    cfg.general.enabled = false;
    let mut c = controller(cfg, vec![vec!["cs2.exe"]], &mouse);
    assert_eq!(c.tick(), TickOutcome::NoChange);
    assert!(mouse.commands().is_empty());
}

#[test]
fn real_process_list_contains_running_processes() {
    use mouse_smart_polyrate::core::SysinfoSource;
    let mut source = SysinfoSource::new().unwrap();
    let names = source.running_executables().unwrap();
    assert!(!names.is_empty());
    assert!(names.iter().all(|n| !n.is_empty()));
}
