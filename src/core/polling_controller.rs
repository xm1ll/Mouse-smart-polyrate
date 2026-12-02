//! Central logic: decides the wanted rate, debounces it, and sends at most
//! one confirmed change per switch.

use crate::core::process_monitor::{ProcessError, ProcessSource};
use crate::core::profile_manager::{desired_rate, Desired, RateSource};
use crate::core::sink::{RateError, RateSink};
use crate::core::state_manager::{ApplicationState, StateManager};
use crate::storage::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatingMode {
    Auto,
    /// Forced rate. Process checks are ignored.
    Manual(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickOutcome {
    /// Desired rate is already active, or debounce is still counting.
    NoChange,
    /// Rate was changed and confirmed by the mouse.
    Switched { from: Option<u32>, to: u32 },
    /// Process list could not be read; nothing was changed.
    ProcessListFailed(ProcessError),
    /// Mouse not reachable; state is DeviceDisconnected.
    Disconnected,
    /// Command failed; state is Error and the last confirmed rate is kept.
    Failed(String),
}

pub struct PollingController<P: ProcessSource, S: RateSink> {
    config: Config,
    mode: OperatingMode,
    processes: P,
    sink: S,
    states: StateManager,
    /// Rate the mouse last confirmed through this controller.
    applied: Option<u32>,
    /// Target seen on the most recent ticks, and how many in a row.
    candidate: Option<Desired>,
    streak: u32,
}

impl<P: ProcessSource, S: RateSink> PollingController<P, S> {
    pub fn new(config: Config, processes: P, sink: S) -> Self {
        Self {
            config,
            mode: OperatingMode::Auto,
            processes,
            sink,
            states: StateManager::new(),
            applied: None,
            candidate: None,
            streak: 0,
        }
    }

    /// Replaces the config. Debounce restarts so the new rules apply cleanly.
    pub fn set_config(&mut self, config: Config) {
        self.config = config;
        self.candidate = None;
        self.streak = 0;
    }

    pub fn set_mode(&mut self, mode: OperatingMode) {
        if self.mode != mode {
            self.mode = mode;
            self.candidate = None;
            self.streak = 0;
        }
    }

    pub fn state(&self) -> &ApplicationState {
        self.states.state()
    }

    pub fn states(&self) -> &StateManager {
        &self.states
    }

    pub fn applied(&self) -> Option<u32> {
        self.applied
    }

    pub fn sink(&self) -> &S {
        &self.sink
    }

    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    /// One check. The caller runs this every `check_interval_ms`.
    pub fn tick(&mut self) -> TickOutcome {
        if !self.config.general.enabled {
            return TickOutcome::NoChange;
        }

        let desired = match self.mode {
            OperatingMode::Manual(hz) => Desired { hertz: hz, source: RateSource::Default },
            OperatingMode::Auto => {
                // With no enabled profile there is nothing to match, so skip the process scan.
                if self.config.profiles.iter().any(|p| p.enabled) {
                    match self.processes.running_executables() {
                        Ok(running) => desired_rate(&self.config, &running),
                        Err(err) => return TickOutcome::ProcessListFailed(err),
                    }
                } else {
                    desired_rate(&self.config, &[])
                }
            }
        };

        if self.candidate.as_ref() == Some(&desired) {
            self.streak += 1;
        } else {
            self.candidate = Some(desired.clone());
            self.streak = 1;
        }

        // Debounce: the same target must hold for N ticks before it is sent.
        if self.streak < self.config.general.debounce_ticks {
            return TickOutcome::NoChange;
        }
        // Dedupe: never resend a rate the mouse already confirmed.
        if self.applied == Some(desired.hertz) {
            return TickOutcome::NoChange;
        }

        self.apply(desired)
    }

    fn apply(&mut self, desired: Desired) -> TickOutcome {
        let from = self.applied;
        match self.sink.set_rate(desired.hertz) {
            Ok(confirmed) => {
                self.applied = Some(confirmed);
                let state = self.state_for(&desired);
                self.states.record_switch(from, confirmed, state);
                TickOutcome::Switched { from, to: confirmed }
            }
            Err(RateError::Disconnected) => {
                // Forget the applied value: after reconnect the rate is applied again.
                self.applied = None;
                self.states.set_state(ApplicationState::DeviceDisconnected);
                TickOutcome::Disconnected
            }
            Err(RateError::Failed(reason)) => {
                self.states.set_state(ApplicationState::Error(reason.clone()));
                TickOutcome::Failed(reason)
            }
        }
    }

    fn state_for(&self, desired: &Desired) -> ApplicationState {
        match self.mode {
            OperatingMode::Manual(_) => ApplicationState::Manual,
            OperatingMode::Auto => match &desired.source {
                RateSource::Profile(name) => ApplicationState::Gaming(name.clone()),
                RateSource::Default => ApplicationState::Normal,
            },
        }
    }
}
