//! Application state as shown in the UI and tray.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationState {
    /// A game profile is active; carries its name.
    Gaming(String),
    /// Auto mode, no game running; default rate applies.
    Normal,
    /// User forced a rate.
    Manual,
    /// Device not reachable. Command sending is stopped.
    DeviceDisconnected,
    /// Last command failed for a reason other than disconnect.
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switch {
    pub from: Option<u32>,
    pub to: u32,
    pub state: ApplicationState,
}

#[derive(Debug)]
pub struct StateManager {
    state: ApplicationState,
    last_switch: Option<Switch>,
}

impl StateManager {
    pub fn new() -> Self {
        Self { state: ApplicationState::Normal, last_switch: None }
    }

    pub fn state(&self) -> &ApplicationState {
        &self.state
    }

    pub fn last_switch(&self) -> Option<&Switch> {
        self.last_switch.as_ref()
    }

    pub fn set_state(&mut self, state: ApplicationState) {
        self.state = state;
    }

    /// Records a confirmed switch and sets the state that goes with it.
    pub fn record_switch(&mut self, from: Option<u32>, to: u32, state: ApplicationState) {
        self.last_switch = Some(Switch { from, to, state: state.clone() });
        self.state = state;
    }
}

impl Default for StateManager {
    fn default() -> Self {
        Self::new()
    }
}
