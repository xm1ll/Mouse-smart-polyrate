//! Lists running executable names. The controller depends on the trait, so
//! tests can feed scripted process lists.

use sysinfo::{ProcessesToUpdate, System};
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
        self.system.refresh_processes(ProcessesToUpdate::All, true);
        let names = self
            .system
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().into_owned())
            .collect();
        Ok(names)
    }
}
