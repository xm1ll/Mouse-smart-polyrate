//! Device manager for one Lamzu mouse: reads and writes polling rate and
//! verifies every write by reading it back.

use std::thread;
use std::time::Duration;

use thiserror::Error;

use crate::hardware::protocol::{self, ProtocolError, Reply, Request, Status, RateFamily};
use crate::hardware::transport::{Transport, TransportError};

/// Number of status polls while the mouse answers `Pending`.
pub const MAX_POLLS: u32 = 50;
pub const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// Pause between a write and its read-back. The probe used 300 ms.
pub const DEFAULT_SETTLE: Duration = Duration::from_millis(300);

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DeviceError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error("mouse answered status {0:?} instead of OK")]
    NotOk(Status),
    #[error("reply echoed page 0x{got_page:02X} cmd 0x{got_cmd:02X}, expected page 0x{want_page:02X} cmd 0x{want_cmd:02X}")]
    EchoMismatch { want_page: u8, want_cmd: u8, got_page: u8, got_cmd: u8 },
    #[error("no reply after {0} polls (mouse asleep or out of range?)")]
    NoReply(u32),
    #[error("{0} Hz is not supported by this connection")]
    Unsupported(u32),
    #[error("unknown polling code 0x{0:02X}")]
    UnknownCode(u8),
    #[error("mouse kept {actual} Hz instead of {expected} Hz")]
    NotApplied { expected: u32, actual: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

pub struct LamzuDevice<T: Transport> {
    transport: T,
    family: RateFamily,
    profile: u8,
    settle: Duration,
    /// Last value the mouse confirmed by reading it back.
    confirmed_hz: Option<u32>,
}

impl<T: Transport> LamzuDevice<T> {
    pub fn new(transport: T, family: RateFamily) -> Self {
        Self { transport, family, profile: 1, settle: DEFAULT_SETTLE, confirmed_hz: None }
    }

    pub fn with_settle(mut self, settle: Duration) -> Self {
        self.settle = settle;
        self
    }

    /// Last polling rate confirmed by a read. `None` until the first read.
    pub fn confirmed_hz(&self) -> Option<u32> {
        self.confirmed_hz
    }

    pub fn family(&self) -> RateFamily {
        self.family
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Battery percent and charging flag. Read-only.
    pub fn read_battery(&mut self) -> Result<Battery, DeviceError> {
        let reply = self.exchange(&protocol::battery_read())?;
        let charging = *reply.payload.first().ok_or(ProtocolError::ShortPayload)? == 1;
        let percent = *reply.payload.get(1).ok_or(ProtocolError::ShortPayload)?;
        if percent > 100 {
            return Err(DeviceError::UnknownCode(percent));
        }
        Ok(Battery { percent, charging })
    }

    pub fn read_polling_rate(&mut self) -> Result<u32, DeviceError> {
        let request = protocol::polling_read(self.profile);
        let reply = self.exchange(&request)?;
        let code = *reply.payload.get(1).ok_or(ProtocolError::ShortPayload)?;
        let hertz = self.family.hertz_for(code).ok_or(DeviceError::UnknownCode(code))?;
        self.confirmed_hz = Some(hertz);
        Ok(hertz)
    }

    /// Sets the polling rate, then reads it back. Succeeds only if the mouse
    /// confirms the new value. If the write fails, the last confirmed value
    /// is kept. If the mouse keeps another value, it is recorded as confirmed.
    pub fn set_polling_rate(&mut self, hertz: u32) -> Result<u32, DeviceError> {
        let code = self.family.code_for(hertz).ok_or(DeviceError::Unsupported(hertz))?;
        if self.confirmed_hz == Some(hertz) {
            return Ok(hertz);
        }
        let request = protocol::polling_write(self.profile, code);
        self.exchange(&request)?;
        if !self.settle.is_zero() {
            thread::sleep(self.settle);
        }
        let actual = self.read_polling_rate()?;
        if actual != hertz {
            return Err(DeviceError::NotApplied { expected: hertz, actual });
        }
        Ok(hertz)
    }

    fn exchange(&mut self, request: &Request) -> Result<Reply, DeviceError> {
        let report = protocol::encode(request)?;
        self.transport.send_feature(&report)?;
        for poll in 0..MAX_POLLS {
            let raw = self.transport.get_feature()?;
            let reply = protocol::parse_reply(&raw)?;
            match reply.status {
                Status::Pending => {
                    if poll + 1 < MAX_POLLS {
                        thread::sleep(POLL_INTERVAL);
                    }
                }
                Status::Ok => {
                    if reply.page != request.page || reply.command != request.command {
                        return Err(DeviceError::EchoMismatch {
                            want_page: request.page,
                            want_cmd: request.command,
                            got_page: reply.page,
                            got_cmd: reply.command,
                        });
                    }
                    return Ok(reply);
                }
                other => return Err(DeviceError::NotOk(other)),
            }
        }
        Err(DeviceError::NoReply(MAX_POLLS))
    }
}
