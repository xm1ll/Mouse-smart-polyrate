//! Transport abstraction: one feature report out, one feature report in.

use crate::hardware::protocol::REPORT_LEN;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TransportError {
    #[error("HID I/O failed: {0}")]
    Io(String),
}

/// A channel that exchanges 65-byte feature reports (report id 0 + 64-byte packet).
pub trait Transport {
    fn send_feature(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), TransportError>;
    fn get_feature(&mut self) -> Result<[u8; REPORT_LEN], TransportError>;
}
