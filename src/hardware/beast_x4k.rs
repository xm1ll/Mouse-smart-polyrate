//! WLmouse Beast X 4K settings protocol (report 4).
//!
//! Decoded from OpenMouse (`src/wlmouse/beast-x-4k.ts`, `src/drivers/wlmouse/beast-x-4k-hid.ts`).
//! Unverified on hardware: the rate can be read and written only when the model
//! is marked verified, so for now writes are refused.
//!
//! Report body, after the report id (63 bytes):
//!   [0..1]  CRC-16/MODBUS of [2..30], little-endian
//!   [2]     command; [3] data length; [4..5] address, little-endian
//!   [6]     reply status, 0xFE or 0xFF on error (0 in requests)
//!   [7..30] data, at most 24 bytes

use thiserror::Error;

use crate::hardware::device::Battery;
use crate::hardware::protocol::RateFamily;
use crate::hardware::transport::TransportError;

pub const REPORT_ID: u8 = 4;
pub const BODY_LEN: usize = 63;
pub const CHUNK_LEN: usize = 24;
pub const SETTINGS_LEN: usize = 0x75;
pub const PROFILE_MAX: u8 = 7;

const CMD_OPEN_SESSION: u8 = 0x01;
const CMD_CLOSE_SESSION: u8 = 0x02;
const CMD_READ_SETTINGS: u8 = 0x05;
const CMD_WRITE_SETTINGS: u8 = 0x06;

const ADDR_HIGH_MODE: usize = 0x0A;
const ADDR_POLLING_INDEX: usize = 0x0B;
/// High-speed mode cannot run above this rate, so it is switched off when the rate goes higher.
const HIGH_MODE_MAX_HZ: u32 = 1000;

const TRIES: u32 = 12;
const TRY_TIMEOUT_MS: u32 = 30;

/// Byte-level transport for report 4: send one 63-byte body, receive one 63-byte body.
pub trait Report4Transport {
    fn send(&mut self, body: &[u8; BODY_LEN]) -> Result<(), TransportError>;
    /// Next input report 4 body, or `None` if nothing arrived within `timeout_ms`.
    fn recv(&mut self, timeout_ms: u32) -> Result<Option<[u8; BODY_LEN]>, TransportError>;
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum Beast4kError {
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("the Beast X 4K did not answer command 0x{0:02X}")]
    NoReply(u8),
    #[error("the Beast X 4K rejected command 0x{command:02X} with status 0x{status:02X}")]
    Rejected { command: u8, status: u8 },
    #[error("the Beast X 4K reported an unknown profile {0}")]
    UnknownProfile(u8),
    #[error("the Beast X 4K returned a short settings read")]
    ShortRead,
    #[error("{0} Hz is not supported by the Beast X 4K")]
    Unsupported(u32),
    #[error("the Beast X 4K kept {actual} Hz instead of {expected} Hz")]
    NotApplied { expected: u32, actual: u32 },
    #[error("writes for this model are not verified on hardware")]
    WritesNotVerified,
}

/// CRC-16/MODBUS (poly 0xA001, init 0xFFFF).
pub fn crc16_modbus(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in bytes {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
    }
    crc
}

/// Builds a request body. Reads pass `length` and no data.
pub fn encode_request(command: u8, address: u16, data: &[u8], length: u8) -> [u8; BODY_LEN] {
    let mut body = [0u8; BODY_LEN];
    body[2] = command;
    body[3] = length;
    body[4] = (address & 0xFF) as u8;
    body[5] = (address >> 8) as u8;
    body[7..7 + data.len()].copy_from_slice(data);
    let crc = crc16_modbus(&body[2..31]);
    body[0] = (crc & 0xFF) as u8;
    body[1] = (crc >> 8) as u8;
    body
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub command: u8,
    pub address: u16,
    pub status: u8,
    pub data: Vec<u8>,
}

pub fn decode_reply(body: &[u8; BODY_LEN]) -> Reply {
    let length = (body[3] as usize).min(CHUNK_LEN);
    Reply {
        command: body[2],
        address: u16::from(body[4]) | (u16::from(body[5]) << 8),
        status: body[6],
        data: body[7..7 + length].to_vec(),
    }
}

/// A Beast X 4K over a report-4 transport.
pub struct Beast4kDevice<T: Report4Transport> {
    transport: T,
    family: RateFamily,
    allow_writes: bool,
    confirmed_hz: Option<u32>,
}

impl<T: Report4Transport> Beast4kDevice<T> {
    /// `allow_writes` must be true only for a model verified on hardware.
    pub fn new(transport: T, allow_writes: bool) -> Self {
        Self { transport, family: RateFamily::Beast4k, allow_writes, confirmed_hz: None }
    }

    pub fn confirmed_hz(&self) -> Option<u32> {
        self.confirmed_hz
    }

    fn exchange(&mut self, command: u8, address: u16, data: &[u8], length: u8) -> Result<Reply, Beast4kError> {
        let body = encode_request(command, address, data, length);
        self.transport.send(&body)?;
        for _ in 0..TRIES {
            if let Some(answer) = self.transport.recv(TRY_TIMEOUT_MS)? {
                let reply = decode_reply(&answer);
                if reply.command == command && reply.address == address {
                    if reply.status == 0xFE || reply.status == 0xFF {
                        return Err(Beast4kError::Rejected { command, status: reply.status });
                    }
                    return Ok(reply);
                }
            }
        }
        Err(Beast4kError::NoReply(command))
    }

    /// Active profile's settings block: `(base address, bytes)`.
    fn read_block(&mut self) -> Result<(u16, Vec<u8>), Beast4kError> {
        let profile = *self.exchange(CMD_READ_SETTINGS, 0, &[], 1)?.data.first().ok_or(Beast4kError::ShortRead)?;
        if profile > PROFILE_MAX {
            return Err(Beast4kError::UnknownProfile(profile));
        }
        let base = u16::from(profile) << 7;
        let mut block = vec![0u8; SETTINGS_LEN];
        for offset in (0..SETTINGS_LEN).step_by(CHUNK_LEN) {
            let length = (SETTINGS_LEN - offset).min(CHUNK_LEN);
            let reply = self.exchange(CMD_READ_SETTINGS, base + offset as u16, &[], length as u8)?;
            if reply.data.len() < length {
                return Err(Beast4kError::ShortRead);
            }
            block[offset..offset + length].copy_from_slice(&reply.data[..length]);
        }
        Ok((base, block))
    }

    /// Read-modify-write of the settings block, inside the vendor's open/close session.
    /// Only chunks that changed are written. The block is read back to confirm.
    fn update(&mut self, edit: impl FnOnce(&mut [u8])) -> Result<Vec<u8>, Beast4kError> {
        let (base, block) = self.read_block()?;
        let mut next = block.clone();
        edit(&mut next);

        self.exchange(CMD_OPEN_SESSION, 0, &[], 0)?;
        let written = (|| -> Result<(), Beast4kError> {
            for offset in (0..SETTINGS_LEN).step_by(CHUNK_LEN) {
                let end = (offset + CHUNK_LEN).min(SETTINGS_LEN);
                if next[offset..end] == block[offset..end] {
                    continue;
                }
                let chunk = &next[offset..end];
                self.exchange(CMD_WRITE_SETTINGS, base + offset as u16, chunk, chunk.len() as u8)?;
            }
            Ok(())
        })();
        // A failed close still leaves the read-back below to catch an unsaved write.
        let _ = self.exchange(CMD_CLOSE_SESSION, 0, &[], 0);
        written?;

        Ok(self.read_block()?.1)
    }

    pub fn read_polling_rate(&mut self) -> Result<u32, Beast4kError> {
        let (_, block) = self.read_block()?;
        let index = block[ADDR_POLLING_INDEX];
        let hz = self.family.hertz_for(u8::from(index)).ok_or(Beast4kError::Unsupported(u32::from(index)))?;
        self.confirmed_hz = Some(hz);
        Ok(hz)
    }

    pub fn set_polling_rate(&mut self, hertz: u32) -> Result<u32, Beast4kError> {
        if !self.allow_writes {
            return Err(Beast4kError::WritesNotVerified);
        }
        let index = self.family.code_for(hertz).ok_or(Beast4kError::Unsupported(hertz))?;
        if self.confirmed_hz == Some(hertz) {
            return Ok(hertz);
        }
        let block = self.update(|b| {
            b[ADDR_POLLING_INDEX] = index;
            if hertz > HIGH_MODE_MAX_HZ {
                b[ADDR_HIGH_MODE] = 0;
            }
        })?;
        let actual = self
            .family
            .hertz_for(block[ADDR_POLLING_INDEX])
            .ok_or(Beast4kError::Unsupported(u32::from(block[ADDR_POLLING_INDEX])))?;
        self.confirmed_hz = Some(actual);
        if actual != hertz {
            return Err(Beast4kError::NotApplied { expected: hertz, actual });
        }
        Ok(hertz)
    }

    pub fn read_battery(&mut self) -> Option<Battery> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simulates the mouse: one profile (0) with a settings block in memory.
    struct Fake {
        memory: Vec<u8>,
        answers: std::collections::VecDeque<[u8; BODY_LEN]>,
        writes: usize,
        silent: bool,
    }

    impl Fake {
        fn new(index: u8) -> Self {
            let mut memory = vec![0u8; 8 * 128];
            memory[ADDR_POLLING_INDEX] = index;
            memory[ADDR_HIGH_MODE] = 1;
            Self { memory, answers: Default::default(), writes: 0, silent: false }
        }
        fn answer(&mut self, command: u8, address: u16, status: u8, data: &[u8], length: u8) {
            let mut body = [0u8; BODY_LEN];
            body[2] = command;
            body[3] = length;
            body[4] = (address & 0xFF) as u8;
            body[5] = (address >> 8) as u8;
            body[6] = status;
            body[7..7 + data.len()].copy_from_slice(data);
            self.answers.push_back(body);
        }
    }

    impl Report4Transport for Fake {
        fn send(&mut self, body: &[u8; BODY_LEN]) -> Result<(), TransportError> {
            let req = decode_reply(body);
            if self.silent {
                return Ok(());
            }
            match req.command {
                // Profile number: address 0, length 1. Block chunks at address 0 use length 24.
                CMD_READ_SETTINGS if req.address == 0 && body[3] == 1 => self.answer(CMD_READ_SETTINGS, 0, 0, &[0], 1),
                CMD_READ_SETTINGS => {
                    let addr = req.address as usize;
                    let len = body[3] as usize;
                    let data = self.memory[addr..addr + len].to_vec();
                    self.answer(CMD_READ_SETTINGS, req.address, 0, &data, len as u8);
                }
                CMD_WRITE_SETTINGS => {
                    let addr = req.address as usize;
                    let len = body[3] as usize;
                    self.memory[addr..addr + len].copy_from_slice(&body[7..7 + len]);
                    self.writes += 1;
                    self.answer(CMD_WRITE_SETTINGS, req.address, 0, &[], len as u8);
                }
                other => self.answer(other, req.address, 0, &[], 0),
            }
            Ok(())
        }
        fn recv(&mut self, _timeout_ms: u32) -> Result<Option<[u8; BODY_LEN]>, TransportError> {
            Ok(self.answers.pop_front())
        }
    }

    #[test]
    fn crc_matches_modbus_check_value() {
        // Standard CRC-16/MODBUS check value for "123456789".
        assert_eq!(crc16_modbus(b"123456789"), 0x4B37);
    }

    #[test]
    fn request_carries_crc_of_its_body() {
        let body = encode_request(CMD_READ_SETTINGS, 0x0010, &[], 4);
        let crc = crc16_modbus(&body[2..31]);
        assert_eq!(body[0], (crc & 0xFF) as u8);
        assert_eq!(body[1], (crc >> 8) as u8);
        assert_eq!(body[2], CMD_READ_SETTINGS);
        assert_eq!(body[3], 4);
        assert_eq!(body[4], 0x10);
    }

    #[test]
    fn reads_1000_hz_from_polling_index() {
        let mut dev = Beast4kDevice::new(Fake::new(3), false);
        assert_eq!(dev.read_polling_rate(), Ok(1000));
        assert_eq!(dev.confirmed_hz(), Some(1000));
    }

    #[test]
    fn writes_are_refused_for_unverified_model() {
        let mut dev = Beast4kDevice::new(Fake::new(3), false);
        assert_eq!(dev.set_polling_rate(4000), Err(Beast4kError::WritesNotVerified));
        assert_eq!(dev.transport.writes, 0);
    }

    #[test]
    fn verified_model_writes_index_and_confirms_by_readback() {
        let mut dev = Beast4kDevice::new(Fake::new(3), true);
        assert_eq!(dev.set_polling_rate(4000), Ok(4000));
        assert_eq!(dev.transport.memory[ADDR_POLLING_INDEX], 5);
        assert_eq!(dev.confirmed_hz(), Some(4000));
        assert!(dev.transport.writes >= 1);
    }

    #[test]
    fn high_mode_is_switched_off_above_1000_hz() {
        let mut dev = Beast4kDevice::new(Fake::new(3), true);
        dev.set_polling_rate(2000).unwrap();
        assert_eq!(dev.transport.memory[ADDR_HIGH_MODE], 0);
    }

    #[test]
    fn unsupported_rate_is_refused() {
        let mut dev = Beast4kDevice::new(Fake::new(3), true);
        assert_eq!(dev.set_polling_rate(8000), Err(Beast4kError::Unsupported(8000)));
    }

    #[test]
    fn silent_mouse_reports_no_reply() {
        let mut fake = Fake::new(3);
        fake.silent = true;
        let mut dev = Beast4kDevice::new(fake, false);
        assert_eq!(dev.read_polling_rate(), Err(Beast4kError::NoReply(CMD_READ_SETTINGS)));
    }
}
