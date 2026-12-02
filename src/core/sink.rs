//! Where the rate goes. The controller depends on this trait only.

use crate::hardware::device::{DeviceError, LamzuDevice};
use crate::hardware::transport::Transport;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateError {
    /// Link to the mouse is gone. Retry after reconnect.
    Disconnected,
    /// Mouse answered, but the command failed or was not confirmed.
    Failed(String),
}

pub trait RateSink {
    /// Sets the rate and returns the value the mouse confirmed.
    fn set_rate(&mut self, hertz: u32) -> Result<u32, RateError>;
}

impl<T: Transport> RateSink for LamzuDevice<T> {
    fn set_rate(&mut self, hertz: u32) -> Result<u32, RateError> {
        self.set_polling_rate(hertz).map_err(|err| match err {
            DeviceError::Transport(_) | DeviceError::NoReply(_) => RateError::Disconnected,
            other => RateError::Failed(other.to_string()),
        })
    }
}
