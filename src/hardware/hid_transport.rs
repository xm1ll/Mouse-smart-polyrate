//! Real HID transport on top of hidapi. Built only with `--features hid`.

use std::ffi::CString;

use hidapi::{HidApi, HidDevice};

use crate::hardware::detect::Candidate;
use crate::hardware::protocol::{REPORT_ID, REPORT_LEN};
use crate::hardware::transport::{Transport, TransportError};

pub struct HidTransport {
    device: HidDevice,
}

fn io(err: impl std::fmt::Display) -> TransportError {
    TransportError::Io(err.to_string())
}

/// Lists every HID interface of the system as [`Candidate`]s.
pub fn list(api: &HidApi) -> Vec<Candidate> {
    api.device_list()
        .map(|info| Candidate {
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            usage_page: info.usage_page(),
            usage: info.usage(),
            path: info.path().to_string_lossy().into_owned(),
        })
        .collect()
}

impl HidTransport {
    pub fn open(api: &HidApi, path: &str) -> Result<Self, TransportError> {
        let c_path = CString::new(path).map_err(io)?;
        let device = api.open_path(&c_path).map_err(io)?;
        Ok(Self { device })
    }
}

impl Transport for HidTransport {
    fn send_feature(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), TransportError> {
        self.device.send_feature_report(report).map_err(io)
    }

    fn get_feature(&mut self) -> Result<[u8; REPORT_LEN], TransportError> {
        let mut buf = [0u8; REPORT_LEN];
        buf[0] = REPORT_ID;
        self.device.get_feature_report(&mut buf).map_err(io)?;
        Ok(buf)
    }
}

/// Report-4 channel for the Beast X 4K: output report 4 out, input report 4 in.
pub struct Report4Hid {
    device: HidDevice,
}

impl Report4Hid {
    pub fn open(api: &HidApi, path: &str) -> Result<Self, TransportError> {
        let c_path = CString::new(path).map_err(io)?;
        let device = api.open_path(&c_path).map_err(io)?;
        Ok(Self { device })
    }
}

impl crate::hardware::beast_x4k::Report4Transport for Report4Hid {
    fn send(&mut self, body: &[u8; crate::hardware::beast_x4k::BODY_LEN]) -> Result<(), TransportError> {
        let mut report = [0u8; crate::hardware::beast_x4k::BODY_LEN + 1];
        report[0] = crate::hardware::beast_x4k::REPORT_ID;
        report[1..].copy_from_slice(body);
        self.device.write(&report).map(|_| ()).map_err(io)
    }

    fn recv(&mut self, timeout_ms: u32) -> Result<Option<[u8; crate::hardware::beast_x4k::BODY_LEN]>, TransportError> {
        let mut buf = [0u8; crate::hardware::beast_x4k::BODY_LEN + 1];
        let n = self.device.read_timeout(&mut buf, timeout_ms as i32).map_err(io)?;
        if n == 0 || buf[0] != crate::hardware::beast_x4k::REPORT_ID {
            return Ok(None);
        }
        let mut body = [0u8; crate::hardware::beast_x4k::BODY_LEN];
        body.copy_from_slice(&buf[1..]);
        Ok(Some(body))
    }
}
