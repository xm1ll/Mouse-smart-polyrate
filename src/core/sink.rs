//! Where the rate goes. The controller depends on these traits only.

use crate::hardware::beast_x4k::{Beast4kDevice, Beast4kError, Report4Transport};
use crate::hardware::device::{Battery, DeviceError, LamzuDevice};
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

/// A connected mouse of any supported protocol: rate control plus reads for display.
pub trait MouseLink: RateSink {
    fn read_rate(&mut self) -> Result<u32, RateError>;
    fn read_battery(&mut self) -> Option<Battery>;
}

impl RateSink for Box<dyn MouseLink> {
    fn set_rate(&mut self, hertz: u32) -> Result<u32, RateError> {
        (**self).set_rate(hertz)
    }
}

fn device_error(err: DeviceError) -> RateError {
    match err {
        DeviceError::Transport(_) | DeviceError::NoReply(_) => RateError::Disconnected,
        other => RateError::Failed(other.to_string()),
    }
}

fn beast_error(err: Beast4kError) -> RateError {
    match err {
        Beast4kError::Transport(_) | Beast4kError::NoReply(_) => RateError::Disconnected,
        other => RateError::Failed(other.to_string()),
    }
}

impl<T: Transport> RateSink for LamzuDevice<T> {
    fn set_rate(&mut self, hertz: u32) -> Result<u32, RateError> {
        self.set_polling_rate(hertz).map_err(device_error)
    }
}

impl<T: Transport> MouseLink for LamzuDevice<T> {
    fn read_rate(&mut self) -> Result<u32, RateError> {
        self.read_polling_rate().map_err(device_error)
    }

    fn read_battery(&mut self) -> Option<Battery> {
        LamzuDevice::read_battery(self).ok()
    }
}

impl<T: Report4Transport> RateSink for Beast4kDevice<T> {
    fn set_rate(&mut self, hertz: u32) -> Result<u32, RateError> {
        self.set_polling_rate(hertz).map_err(beast_error)
    }
}

impl<T: Report4Transport> MouseLink for Beast4kDevice<T> {
    fn read_rate(&mut self) -> Result<u32, RateError> {
        self.read_polling_rate().map_err(beast_error)
    }

    fn read_battery(&mut self) -> Option<Battery> {
        Beast4kDevice::read_battery(self)
    }
}
