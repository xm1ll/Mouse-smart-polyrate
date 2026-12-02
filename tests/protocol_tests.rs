use mouse_smart_polyrate::hardware::detect::{find_config_channel, Candidate, DetectError};
use mouse_smart_polyrate::hardware::protocol::{
    build_reply, encode, parse_reply, polling_write, RateFamily, Status, REPORT_LEN,
};

#[test]
fn write_request_carries_profile_and_code() {
    let report = encode(&polling_write(1, 0x10)).unwrap();
    // report: id, status, reserved, target, length, page, command, profile, code
    assert_eq!(&report[..9], &[0x00, 0x00, 0x00, 0x02, 0x02, 0x01, 0x00, 0x01, 0x10]);
}

#[test]
fn build_then_parse_roundtrip() {
    let raw = build_reply(Status::Ok, 0x02, 0x02, 0x01, 0x80, &[0x01, 0x40]);
    let reply = parse_reply(&raw).unwrap();
    assert_eq!(reply.status, Status::Ok);
    assert_eq!(reply.payload, vec![0x01, 0x40]);
}

#[test]
fn every_supported_rate_roundtrips_through_its_family() {
    for family in [RateFamily::Wired1k, RateFamily::Wireless8k] {
        for hz in family.supported_hertz() {
            let code = family.code_for(hz).unwrap();
            assert_eq!(family.hertz_for(code), Some(hz), "{family:?} {hz} Hz");
        }
    }
}

#[test]
fn unknown_status_byte_is_kept() {
    let mut raw = [0u8; REPORT_LEN];
    raw[1] = 0x77;
    assert_eq!(parse_reply(&raw).unwrap().status, Status::Other(0x77));
}

#[test]
fn detection_error_messages_are_stable() {
    assert_eq!(DetectError::NotFound.to_string(), "no Lamzu config channel found");
    let _unused = Candidate {
        vendor_id: 0, product_id: 0, usage_page: 0, usage: 0, path: String::new(),
    };
    assert!(find_config_channel(&[]).is_err());
}
