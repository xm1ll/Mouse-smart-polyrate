//! Scripted mock of a Lamzu mouse for tests. Simulates the profile page:
//! reads return the stored code, writes store the new code (unless told to ignore them).

use std::collections::VecDeque;

use crate::hardware::protocol::{
    build_reply, CMD_BATTERY, CMD_POLLING_READ, CMD_POLLING_WRITE, PAGE_DEVICE, PAGE_PROFILE,
    REPORT_LEN, Status,
};
use crate::hardware::transport::{Transport, TransportError};

pub struct MockTransport {
    /// Polling code the simulated mouse currently holds.
    pub code: u8,
    /// Number of `Pending` replies before each real reply.
    pub pending_before_ok: u32,
    /// Accept writes with OK but do not store them.
    pub ignore_writes: bool,
    /// Answer writes with `Unsupported`.
    pub reject_writes: bool,
    /// Fail every send with an I/O error.
    pub fail_io: bool,
    /// Battery as `(charging, percent)`. `None` answers `Unsupported`.
    pub battery: Option<(u8, u8)>,
    /// Every report sent, in order.
    pub sent: Vec<[u8; REPORT_LEN]>,
    queue: VecDeque<[u8; REPORT_LEN]>,
}

impl MockTransport {
    pub fn with_code(code: u8) -> Self {
        Self {
            code,
            pending_before_ok: 0,
            ignore_writes: false,
            reject_writes: false,
            fail_io: false,
            battery: None,
            sent: Vec::new(),
            queue: VecDeque::new(),
        }
    }

    pub fn writes_sent(&self) -> usize {
        self.sent.iter().filter(|r| r[5] == PAGE_PROFILE && r[6] == CMD_POLLING_WRITE).count()
    }
}

impl Transport for MockTransport {
    fn send_feature(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), TransportError> {
        if self.fail_io {
            return Err(TransportError::Io("mock failure".into()));
        }
        self.sent.push(*report);
        self.queue.clear();

        let target = report[3];
        let length = report[4];
        let page = report[5];
        let command = report[6];
        let profile = report[7];
        let value = report[8];

        if page == PAGE_PROFILE && command == CMD_POLLING_READ {
            for _ in 0..self.pending_before_ok {
                self.queue.push_back(build_reply(Status::Pending, target, length, page, command, &[]));
            }
            self.queue.push_back(build_reply(
                Status::Ok, target, length, page, command, &[profile, self.code],
            ));
        } else if page == PAGE_PROFILE && command == CMD_POLLING_WRITE {
            if self.reject_writes {
                self.queue.push_back(build_reply(Status::Unsupported, target, length, page, command, &[]));
            } else {
                if !self.ignore_writes {
                    self.code = value;
                }
                self.queue.push_back(build_reply(
                    Status::Ok, target, length, page, command, &[profile, value],
                ));
            }
        } else if page == PAGE_DEVICE && command == CMD_BATTERY {
            match self.battery {
                Some((charging, percent)) => self.queue.push_back(build_reply(
                    Status::Ok, target, length, page, command, &[charging, percent],
                )),
                None => self.queue.push_back(build_reply(Status::Unsupported, target, length, page, command, &[])),
            }
        } else {
            self.queue.push_back(build_reply(Status::Unsupported, target, length, page, command, &[]));
        }
        Ok(())
    }

    fn get_feature(&mut self) -> Result<[u8; REPORT_LEN], TransportError> {
        Ok(self.queue.pop_front().unwrap_or([0u8; REPORT_LEN]))
    }
}
