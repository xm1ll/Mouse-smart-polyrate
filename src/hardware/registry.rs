//! Registry of mouse models the app knows how to talk to.
//!
//! Adding a mouse means adding one entry here, plus a protocol module if the
//! protocol is new. The controller and the GUI read this list; they do not
//! depend on any brand.
//!
//! `Verification::Verified` means the rate read/write was tested on a real
//! device of this model. `Unverified` means the id comes from the catalogue
//! only, and the app must not claim it works. Writes to an unverified model
//! are refused by the device layer.

use crate::hardware::protocol::RateFamily;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verification {
    /// Read and write of the polling rate were tested on hardware.
    Verified,
    /// Known from the catalogue only. Not tested on hardware.
    Unverified,
}

/// Which protocol talks to the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    /// CompX-style feature reports (Lamzu, and WLmouse Ying).
    Compx,
    /// WLmouse Beast X 4K: output/input report 4 with CRC-16 framing.
    Beast4k,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedModel {
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: &'static str,
    pub family: RateFamily,
    pub connection: Connection,
    pub protocol: Protocol,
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
/// WLmouse's vendor id (Beast X 4K, Ying).
pub const WLMOUSE_VENDOR_ID: u16 = 0x36A7;

pub const SUPPORTED: &[SupportedModel] = &[
    SupportedModel {
        vendor_id: LAMZU_VENDOR_ID,
        product_id: 0x001E,
        name: "Maya X (8K receiver)",
        family: RateFamily::Wireless8k,
        connection: Connection::Receiver8k,
        protocol: Protocol::Compx,
        verification: Verification::Verified,
    },
    SupportedModel {
        vendor_id: LAMZU_VENDOR_ID,
        product_id: 0x001D,
        name: "Maya X (1K receiver)",
        family: RateFamily::Wired1k,
        connection: Connection::Receiver1k,
        protocol: Protocol::Compx,
        verification: Verification::Unverified,
    },
    SupportedModel {
        vendor_id: LAMZU_VENDOR_ID,
        product_id: 0x001C,
        name: "Maya X (wired)",
        family: RateFamily::Wired1k,
        connection: Connection::Wired,
        protocol: Protocol::Compx,
        verification: Verification::Unverified,
    },
    SupportedModel {
        vendor_id: WLMOUSE_VENDOR_ID,
        product_id: 0xA874,
        name: "WLmouse Ying (wireless)",
        family: RateFamily::Wireless8k,
        connection: Connection::Receiver8k,
        protocol: Protocol::Compx,
        verification: Verification::Unverified,
    },
    SupportedModel {
        vendor_id: WLMOUSE_VENDOR_ID,
        product_id: 0xA875,
        name: "WLmouse Ying (wired)",
        family: RateFamily::Wired1k,
        connection: Connection::Wired,
        protocol: Protocol::Compx,
        verification: Verification::Unverified,
    },
    SupportedModel {
        vendor_id: WLMOUSE_VENDOR_ID,
        product_id: 0xA887,
        name: "WLmouse Beast X 4K",
        family: RateFamily::Beast4k,
        connection: Connection::Wired,
        protocol: Protocol::Beast4k,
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
    fn new_wlmouse_models_are_unverified() {
        for pid in [0xA874, 0xA875, 0xA887] {
            let m = find(WLMOUSE_VENDOR_ID, pid).unwrap();
            assert_eq!(m.verification, Verification::Unverified);
        }
        assert_eq!(find(WLMOUSE_VENDOR_ID, 0xA887).unwrap().protocol, Protocol::Beast4k);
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
