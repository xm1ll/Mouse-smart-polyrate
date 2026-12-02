//! CompX-framed Lamzu protocol, profile page (0x01).
//!
//! Layout of a 65-byte feature report (verified on hardware, see docs/LAMZU_PROTOCOL.md):
//!
//! | report idx | packet idx | field            |
//! |-----------|-----------|------------------|
//! | 0         | -         | report id (0)    |
//! | 1         | 0         | status           |
//! | 3         | 2         | target (0x02 mouse) |
//! | 4         | 3         | length           |
//! | 5         | 4         | page             |
//! | 6         | 5         | command          |
//! | 7..       | 6..       | arguments/payload |

use thiserror::Error;

pub const REPORT_ID: u8 = 0;
pub const REPORT_LEN: usize = 65;
pub const PACKET_LEN: usize = 64;
pub const HEADER_LEN: usize = 6;

pub const TARGET_MOUSE: u8 = 0x02;
pub const PAGE_PROFILE: u8 = 0x01;
pub const PAGE_DEVICE: u8 = 0x00;
pub const CMD_BATTERY: u8 = 0x83;
pub const CMD_POLLING_READ: u8 = 0x80;
pub const CMD_POLLING_WRITE: u8 = 0x00;
/// Length field the official driver sends for polling-rate requests.
pub const POLLING_LENGTH: u8 = 0x02;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Request,
    Pending,
    Ok,
    Unsupported,
    Busy,
    Other(u8),
}

impl Status {
    pub fn from_byte(byte: u8) -> Self {
        match byte {
            0x00 => Status::Request,
            0xA0 => Status::Pending,
            0xA1 => Status::Ok,
            0xA2 => Status::Unsupported,
            0xA3 => Status::Busy,
            other => Status::Other(other),
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("feature report must be {REPORT_LEN} bytes, got {0}")]
    BadLength(usize),
    #[error("request arguments are longer than {}", PACKET_LEN - HEADER_LEN)]
    TooLong,
    #[error("reply payload is shorter than expected")]
    ShortPayload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub target: u8,
    pub length: u8,
    pub page: u8,
    pub command: u8,
    pub args: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: Status,
    pub target: u8,
    pub length: u8,
    pub page: u8,
    pub command: u8,
    pub payload: Vec<u8>,
}

/// Encodes a request as a 65-byte feature report.
pub fn encode(request: &Request) -> Result<[u8; REPORT_LEN], ProtocolError> {
    if request.args.len() > PACKET_LEN - HEADER_LEN {
        return Err(ProtocolError::TooLong);
    }
    let mut report = [0u8; REPORT_LEN];
    report[0] = REPORT_ID;
    // report[1] (packet status) stays 0x00 = request
    report[3] = request.target;
    report[4] = request.length;
    report[5] = request.page;
    report[6] = request.command;
    report[7..7 + request.args.len()].copy_from_slice(&request.args);
    Ok(report)
}

/// Parses a 65-byte feature report into a [`Reply`].
pub fn parse_reply(report: &[u8]) -> Result<Reply, ProtocolError> {
    if report.len() != REPORT_LEN {
        return Err(ProtocolError::BadLength(report.len()));
    }
    let packet = &report[1..];
    let length = packet[3];
    let payload_len = (length as usize).min(PACKET_LEN - HEADER_LEN);
    Ok(Reply {
        status: Status::from_byte(packet[0]),
        target: packet[2],
        length,
        page: packet[4],
        command: packet[5],
        payload: packet[6..6 + payload_len].to_vec(),
    })
}

/// Builds a reply report. Used by the mock transport and tests.
pub fn build_reply(
    status: Status,
    target: u8,
    length: u8,
    page: u8,
    command: u8,
    payload: &[u8],
) -> [u8; REPORT_LEN] {
    let status_byte = match status {
        Status::Request => 0x00,
        Status::Pending => 0xA0,
        Status::Ok => 0xA1,
        Status::Unsupported => 0xA2,
        Status::Busy => 0xA3,
        Status::Other(b) => b,
    };
    let mut report = [0u8; REPORT_LEN];
    report[0] = REPORT_ID;
    report[1] = status_byte;
    report[3] = target;
    report[4] = length;
    report[5] = page;
    report[6] = command;
    report[7..7 + payload.len()].copy_from_slice(payload);
    report
}

/// Read the polling rate of a profile.
pub fn polling_read(profile: u8) -> Request {
    Request {
        target: TARGET_MOUSE,
        length: POLLING_LENGTH,
        page: PAGE_PROFILE,
        command: CMD_POLLING_READ,
        args: vec![profile],
    }
}

/// Battery state. Reply payload is `[charging, percent]` (OpenMouse driver).
pub fn battery_read() -> Request {
    Request {
        target: TARGET_MOUSE,
        length: POLLING_LENGTH,
        page: PAGE_DEVICE,
        command: CMD_BATTERY,
        args: vec![],
    }
}

/// Write a polling-rate code to a profile.
pub fn polling_write(profile: u8, code: u8) -> Request {
    Request {
        target: TARGET_MOUSE,
        length: POLLING_LENGTH,
        page: PAGE_PROFILE,
        command: CMD_POLLING_WRITE,
        args: vec![profile, code],
    }
}

/// Which polling-rate code table a connection uses.
///
/// Both families encode 1000 Hz with different codes; the connection decides
/// the family, not the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateFamily {
    /// Wired and 1K receiver: 125, 250, 500, 1000 Hz.
    Wired1k,
    /// 8K receiver: 1000, 2000, 4000, 8000 Hz.
    ///
    /// 500 Hz is deliberately absent. The OpenMouse table lists it as a rate,
    /// but no capture shows its code in this family, and the project rule is
    /// not to send unverified bytes.
    Wireless8k,
    /// WLmouse Beast X 4K: the settings block stores an index into
    /// 125, 250, 500, 1000, 2000, 4000 Hz (OpenMouse `WLMOUSE_4K_POLLING_RATES`).
    Beast4k,
}

const BEAST_4K_TABLE: &[(u32, u8)] = &[(125, 0), (250, 1), (500, 2), (1000, 3), (2000, 4), (4000, 5)];
const WIRED_1K_TABLE: &[(u32, u8)] = &[(125, 0x08), (250, 0x04), (500, 0x02), (1000, 0x01)];
const WIRELESS_8K_TABLE: &[(u32, u8)] = &[(1000, 0x10), (2000, 0x20), (4000, 0x40), (8000, 0x80)];

impl RateFamily {
    pub fn table(self) -> &'static [(u32, u8)] {
        match self {
            RateFamily::Wired1k => WIRED_1K_TABLE,
            RateFamily::Wireless8k => WIRELESS_8K_TABLE,
            RateFamily::Beast4k => BEAST_4K_TABLE,
        }
    }

    pub fn code_for(self, hertz: u32) -> Option<u8> {
        self.table().iter().find(|(hz, _)| *hz == hertz).map(|(_, code)| *code)
    }

    /// Decodes a rate code read from the mouse.
    ///
    /// The 8K receiver can report 1000 Hz with the 125–1000 code `0x01` (seen on
    /// hardware after the mouse was set to 1000 Hz from the wired family). Reads
    /// accept that code; writes still use the 8K table code only.
    pub fn hertz_for(self, code: u8) -> Option<u32> {
        if let Some(hz) = self.table().iter().find(|(_, c)| *c == code).map(|(hz, _)| *hz) {
            return Some(hz);
        }
        match self {
            RateFamily::Wireless8k if code == 0x01 => Some(1000),
            _ => None,
        }
    }

    pub fn supported_hertz(self) -> Vec<u32> {
        self.table().iter().map(|(hz, _)| *hz).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_matches_captured_read_request() {
        // Captured read request from the probe: 00 00 02 02 01 80 01 ...
        let report = encode(&polling_read(1)).unwrap();
        assert_eq!(&report[..8], &[0x00, 0x00, 0x00, 0x02, 0x02, 0x01, 0x80, 0x01]);
    }

    #[test]
    fn parse_reply_reads_captured_ok_reply() {
        // Captured on hardware: a1 00 02 02 01 80 01 80 ...
        let mut raw = [0u8; REPORT_LEN];
        raw[1..9].copy_from_slice(&[0xa1, 0x00, 0x02, 0x02, 0x01, 0x80, 0x01, 0x80]);
        let reply = parse_reply(&raw).unwrap();
        assert_eq!(reply.status, Status::Ok);
        assert_eq!(reply.target, TARGET_MOUSE);
        assert_eq!(reply.page, PAGE_PROFILE);
        assert_eq!(reply.command, CMD_POLLING_READ);
        assert_eq!(reply.payload, vec![0x01, 0x80]);
    }

    #[test]
    fn parse_reply_rejects_wrong_length() {
        assert_eq!(parse_reply(&[0u8; 64]), Err(ProtocolError::BadLength(64)));
    }

    #[test]
    fn encode_rejects_oversized_args() {
        let req = Request { target: 2, length: 0, page: 1, command: 0, args: vec![0; 59] };
        assert_eq!(encode(&req), Err(ProtocolError::TooLong));
    }

    #[test]
    fn captured_codes_decode_to_expected_rates() {
        assert_eq!(RateFamily::Wireless8k.hertz_for(0x80), Some(8000));
        assert_eq!(RateFamily::Wireless8k.hertz_for(0x40), Some(4000));
        assert_eq!(RateFamily::Wireless8k.hertz_for(0x10), Some(1000));
        assert_eq!(RateFamily::Wired1k.hertz_for(0x01), Some(1000));
    }

    #[test]
    fn same_code_means_different_rate_per_family() {
        // 0x01 is 1000 Hz on the wired family. The 8K receiver also reports it on read,
        // but writes to 1000 Hz still use the 8K code 0x10.
        assert_eq!(RateFamily::Wired1k.hertz_for(0x01), Some(1000));
        assert_eq!(RateFamily::Wireless8k.hertz_for(0x01), Some(1000));
        assert_eq!(RateFamily::Wireless8k.code_for(1000), Some(0x10));
    }

    #[test]
    fn unknown_code_still_rejected_on_8k() {
        assert_eq!(RateFamily::Wireless8k.hertz_for(0x55), None);
    }

    #[test]
    fn no_500hz_in_8k_family() {
        assert_eq!(RateFamily::Wireless8k.code_for(500), None);
    }
}
