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

pub fn find_config_channel(candidates: &[Candidate]) -> Result<(&Candidate, MouseModel), DetectError> {
    let matches: Vec<(&Candidate, MouseModel)> = candidates
        .iter()
        .filter(|c| {
            c.vendor_id == LAMZU_VENDOR_ID
                && c.usage_page == CONFIG_USAGE_PAGE
                && c.usage == CONFIG_USAGE
        })
        .filter_map(|c| model_for_product(c.product_id).map(|m| (c, m)))
        .collect();
    match matches.len() {
        0 => Err(DetectError::NotFound),
        1 => Ok(matches[0]),
        n => Err(DetectError::Ambiguous(n)),
    }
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
}
