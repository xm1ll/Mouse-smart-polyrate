//! Registry of mouse models the app knows how to talk to.
//!
//! Adding a mouse means adding one entry here, plus a protocol module if the
//! protocol is new. The controller and the GUI read this list; they do not
//! depend on any brand.
//!
//! `Verification::Verified` means the rate read/write was tested on a real
//! device of this model. `Unverified` means the id comes from the catalogue
//! only, and the app must not claim it works.

use crate::hardware::protocol::RateFamily;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verification {
    /// Read and write of the polling rate were tested on hardware.
    Verified,
    /// Known from the catalogue only. Not tested on hardware.
    Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedModel {
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: &'static str,
    pub family: RateFamily,
    pub connection: Connection,
    pub verification: Verification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    Wired,
    Receiver1k,
    Receiver8k,
}

/// Lamzu's own vendor id, used by Maya X and its receivers.
pub const LAMZU_VENDOR_ID: u16 = 0x373E;

pub const SUPPORTED: &[SupportedModel] = &[
    SupportedModel {
        vendor_id: LAMZU_VENDOR_ID,
        product_id: 0x001E,
        name: "Maya X (8K receiver)",
        family: RateFamily::Wireless8k,
        connection: Connection::Receiver8k,
        verification: Verification::Verified,
    },
    SupportedModel {
        vendor_id: LAMZU_VENDOR_ID,
        product_id: 0x001D,
        name: "Maya X (1K receiver)",
        family: RateFamily::Wired1k,
        connection: Connection::Receiver1k,
        verification: Verification::Unverified,
    },
    SupportedModel {
        vendor_id: LAMZU_VENDOR_ID,
        product_id: 0x001C,
        name: "Maya X (wired)",
        family: RateFamily::Wired1k,
        connection: Connection::Wired,
        verification: Verification::Unverified,
    },
];

/// Looks up a model by vendor and product id.
pub fn find(vendor_id: u16, product_id: u16) -> Option<&'static SupportedModel> {
    SUPPORTED
        .iter()
        .find(|m| m.vendor_id == vendor_id && m.product_id == product_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maya_x_8k_receiver_is_verified() {
        let m = find(LAMZU_VENDOR_ID, 0x001E).unwrap();
        assert_eq!(m.verification, Verification::Verified);
        assert_eq!(m.family, RateFamily::Wireless8k);
    }

    #[test]
    fn other_maya_x_connections_are_not_claimed_as_verified() {
        for pid in [0x001C, 0x001D] {
            assert_eq!(find(LAMZU_VENDOR_ID, pid).unwrap().verification, Verification::Unverified);
        }
    }

    #[test]
    fn unknown_device_is_not_supported() {
        assert!(find(0x1234, 0x5678).is_none());
        assert!(find(LAMZU_VENDOR_ID, 0x0999).is_none());
    }

    #[test]
    fn product_ids_are_unique_per_vendor() {
        for (i, a) in SUPPORTED.iter().enumerate() {
            for b in &SUPPORTED[i + 1..] {
                assert!(!(a.vendor_id == b.vendor_id && a.product_id == b.product_id));
            }
        }
    }
}
