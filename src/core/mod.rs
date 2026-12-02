//! Core engine: process monitoring, profile selection, rate control, state.

pub mod polling_controller;
pub mod process_monitor;
pub mod profile_manager;
pub mod sink;
pub mod state_manager;

pub use polling_controller::{OperatingMode, PollingController, TickOutcome};
pub use process_monitor::{ProcessError, ProcessSource, SysinfoSource};
pub use profile_manager::{desired_rate, select, Desired, RateSource};
pub use sink::{RateError, RateSink};
pub use state_manager::{ApplicationState, StateManager, Switch};
