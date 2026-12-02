//! Hardware layer: protocol codec, device manager, transports.

pub mod detect;
pub mod device;
pub mod mock;
pub mod protocol;
pub mod registry;
pub mod transport;

#[cfg(feature = "hid")]
pub mod hid_transport;

pub use detect::{find_config_channel, Candidate, DetectError, MouseModel};
pub use device::{DeviceError, LamzuDevice};
pub use protocol::RateFamily;
pub use transport::{Transport, TransportError};
