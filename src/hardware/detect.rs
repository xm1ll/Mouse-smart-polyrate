//! Picks the Lamzu config channel from a list of HID interfaces.
//! Pure logic, so it is testable without hardware.

use thiserror::Error;

use crate::hardware::protocol::RateFamily;
use crate::hardware::registry;

pub const LAMZU_VENDOR_ID: u16 = registry::LAMZU_VENDOR_ID;
/// Config channel: usage page 0xFFFF, usage 0x0000 (MI_02 on the 8K receiver).
pub const CONFIG_USAGE_PAGE: u16 = 0xFFFF;
pub const CONFIG_USAGE: u16 = 0x0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub vendor_id: u16,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseModel {
    pub name: &'static str,
    pub family: RateFamily,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DetectError {
    #[error("no Lamzu config channel found")]
    NotFound,
    #[error("{0} Lamzu config channels found; expected one")]
    Ambiguous(usize),
}

/// Maps a Lamzu product id to a model, using the registry. Unknown ids give `None`.
pub fn model_for_product(product_id: u16) -> Option<MouseModel> {
    registry::find(LAMZU_VENDOR_ID, product_id).map(|m| MouseModel { name: m.name, family: m.family })
}

/// Finds the config channel of a CompX-protocol mouse (Lamzu, WLmouse Ying).
pub fn find_config_channel(candidates: &[Candidate]) -> Result<(&Candidate, MouseModel), DetectError> {
    let matches: Vec<(&Candidate, MouseModel)> = candidates
        .iter()
        .filter(|c| c.usage_page == CONFIG_USAGE_PAGE && c.usage == CONFIG_USAGE)
        .filter_map(|c| {
            let m = registry::find(c.vendor_id, c.product_id)?;
            (m.protocol == registry::Protocol::Compx).then_some((c, MouseModel { name: m.name, family: m.family }))
        })
        .collect();
    match matches.len() {
        0 => Err(DetectError::NotFound),
        1 => Ok(matches[0]),
        n => Err(DetectError::Ambiguous(n)),
    }
}

/// Interfaces of Beast X 4K (report-4 protocol). Which one answers is found by trying them.
pub fn find_beast_channels(candidates: &[Candidate]) -> Vec<&Candidate> {
    candidates
        .iter()
        .filter(|c| {
            registry::find(c.vendor_id, c.product_id).is_some_and(|m| m.protocol == registry::Protocol::Beast4k)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(pid: u16, page: u16, usage: u16) -> Candidate {
        Candidate {
            vendor_id: LAMZU_VENDOR_ID,
            product_id: pid,
            usage_page: page,
            usage,
            path: format!("path-{pid:04x}-{page:04x}-{usage:04x}"),
        }
    }

    #[test]
    fn picks_config_channel_of_8k_receiver() {
        let list = vec![cand(0x001E, 0x0001, 0x0002), cand(0x001E, 0xFFFF, 0x0000)];
        let (c, model) = find_config_channel(&list).unwrap();
        assert_eq!(c.usage_page, 0xFFFF);
        assert_eq!(model.family, RateFamily::Wireless8k);
    }

    #[test]
    fn missing_config_channel_is_error() {
        let list = vec![cand(0x001E, 0x0001, 0x0002)];
        assert_eq!(find_config_channel(&list), Err(DetectError::NotFound));
    }

    #[test]
    fn unknown_product_is_ignored() {
        let list = vec![cand(0x0999, 0xFFFF, 0x0000)];
        assert_eq!(find_config_channel(&list), Err(DetectError::NotFound));
    }

    #[test]
    fn two_config_channels_are_ambiguous() {
        let list = vec![cand(0x001E, 0xFFFF, 0x0000), cand(0x001C, 0xFFFF, 0x0000)];
        assert_eq!(find_config_channel(&list), Err(DetectError::Ambiguous(2)));
    }

    fn wl(pid: u16, page: u16, usage: u16) -> Candidate {
        Candidate { vendor_id: 0x36A7, product_id: pid, usage_page: page, usage, path: format!("wl-{pid:04x}") }
    }

    #[test]
    fn finds_wlmouse_ying_config_channel() {
        let list = vec![wl(0xA874, 0xFFFF, 0x0000)];
        let (c, model) = find_config_channel(&list).unwrap();
        assert_eq!(c.product_id, 0xA874);
        assert_eq!(model.name, "WLmouse Ying (wireless)");
    }

    #[test]
    fn beast_x4k_interfaces_are_found_regardless_of_usage() {
        let list = vec![wl(0xA887, 0x0001, 0x0002), wl(0xA887, 0xFF00, 0x0001), wl(0xA874, 0xFFFF, 0x0000)];
        let found = find_beast_channels(&list);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|c| c.product_id == 0xA887));
    }

    #[test]
    fn beast_is_not_treated_as_compx() {
        let list = vec![wl(0xA887, 0xFFFF, 0x0000)];
        assert_eq!(find_config_channel(&list), Err(DetectError::NotFound));
    }
}
