//! Lists running executable names. The controller depends on the trait, so
//! tests can feed scripted process lists.

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use thiserror::Error;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum ProcessError {
    #[error("cannot list processes: {0}")]
    Listing(String),
}

pub trait ProcessSource {
    /// File names of running processes, e.g. `cs2.exe`. May repeat.
    fn running_executables(&mut self) -> Result<Vec<String>, ProcessError>;
}

/// Windows process list via sysinfo.
pub struct SysinfoSource {
    system: System,
}

impl SysinfoSource {
    pub fn new() -> Result<Self, ProcessError> {
        let system = System::new().map_err(|e| ProcessError::Listing(e.to_string()))?;
        Ok(Self { system })
    }
}

impl ProcessSource for SysinfoSource {
    fn running_executables(&mut self) -> Result<Vec<String>, ProcessError> {
        // Names only: skip CPU, memory and disk figures, which cost the most to read.
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let names = self
            .system
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().into_owned())
            .collect();
        Ok(names)
    }
}
