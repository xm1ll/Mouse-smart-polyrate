use std::time::Duration;

use mouse_smart_polyrate::hardware::device::{DeviceError, LamzuDevice, MAX_POLLS};
use mouse_smart_polyrate::hardware::mock::MockTransport;
use mouse_smart_polyrate::hardware::protocol::{build_reply, RateFamily, Status, REPORT_LEN};
use mouse_smart_polyrate::hardware::transport::{Transport, TransportError};

fn device(code: u8) -> LamzuDevice<MockTransport> {
    LamzuDevice::new(MockTransport::with_code(code), RateFamily::Wireless8k)
        .with_settle(Duration::ZERO)
}

#[test]
fn reads_8000_hz_like_the_real_mouse() {
    let mut dev = device(0x80);
    assert_eq!(dev.read_polling_rate(), Ok(8000));
    assert_eq!(dev.confirmed_hz(), Some(8000));
}

#[test]
fn waits_through_pending_replies() {
    let mut mock = MockTransport::with_code(0x80);
    mock.pending_before_ok = 3;
    let mut dev = LamzuDevice::new(mock, RateFamily::Wireless8k).with_settle(Duration::ZERO);
    assert_eq!(dev.read_polling_rate(), Ok(8000));
}

#[test]
fn gives_up_after_max_polls() {
    let mut mock = MockTransport::with_code(0x80);
    mock.pending_before_ok = MAX_POLLS + 5;
    let mut dev = LamzuDevice::new(mock, RateFamily::Wireless8k).with_settle(Duration::ZERO);
    assert_eq!(dev.read_polling_rate(), Err(DeviceError::NoReply(MAX_POLLS)));
}

#[test]
fn unknown_code_is_error_and_keeps_confirmed_state() {
    let mut dev = device(0x55);
    assert_eq!(dev.read_polling_rate(), Err(DeviceError::UnknownCode(0x55)));
    assert_eq!(dev.confirmed_hz(), None);
}

#[test]
fn set_changes_rate_and_verifies_by_readback() {
    let mut dev = device(0x80);
    dev.read_polling_rate().unwrap();
    assert_eq!(dev.set_polling_rate(1000), Ok(1000));
    assert_eq!(dev.confirmed_hz(), Some(1000));
    assert_eq!(dev.set_polling_rate(8000), Ok(8000));
    assert_eq!(dev.confirmed_hz(), Some(8000));
    assert_eq!(dev.transport().writes_sent(), 2);
}

#[test]
fn set_to_already_confirmed_rate_sends_nothing() {
    let mut dev = device(0x80);
    dev.read_polling_rate().unwrap();
    let sent_before = dev.transport().sent.len();
    assert_eq!(dev.set_polling_rate(8000), Ok(8000));
    assert_eq!(dev.transport().sent.len(), sent_before);
}

#[test]
fn set_ignored_by_mouse_is_reported_and_state_follows_the_mouse() {
    let mut mock = MockTransport::with_code(0x80);
    mock.ignore_writes = true;
    let mut dev = LamzuDevice::new(mock, RateFamily::Wireless8k).with_settle(Duration::ZERO);
    dev.read_polling_rate().unwrap();
    assert_eq!(
        dev.set_polling_rate(1000),
        Err(DeviceError::NotApplied { expected: 1000, actual: 8000 })
    );
    assert_eq!(dev.confirmed_hz(), Some(8000));
}

#[test]
fn rejected_write_keeps_last_confirmed_rate() {
    let mut mock = MockTransport::with_code(0x80);
    mock.reject_writes = true;
    let mut dev = LamzuDevice::new(mock, RateFamily::Wireless8k).with_settle(Duration::ZERO);
    dev.read_polling_rate().unwrap();
    assert_eq!(dev.set_polling_rate(1000), Err(DeviceError::NotOk(Status::Unsupported)));
    assert_eq!(dev.confirmed_hz(), Some(8000));
}

#[test]
fn unsupported_rate_is_rejected_before_any_write() {
    let mut dev = device(0x80);
    dev.read_polling_rate().unwrap();
    let sent_before = dev.transport().sent.len();
    assert_eq!(dev.set_polling_rate(500), Err(DeviceError::Unsupported(500)));
    assert_eq!(dev.transport().sent.len(), sent_before);
}

#[test]
fn io_failure_surfaces_as_transport_error() {
    let mut mock = MockTransport::with_code(0x80);
    mock.fail_io = true;
    let mut dev = LamzuDevice::new(mock, RateFamily::Wireless8k).with_settle(Duration::ZERO);
    assert_eq!(
        dev.read_polling_rate(),
        Err(DeviceError::Transport(TransportError::Io("mock failure".into())))
    );
}

/// Transport that always answers with a reply for a different command.
struct WrongEcho {
    queued: Option<[u8; REPORT_LEN]>,
}

impl Transport for WrongEcho {
    fn send_feature(&mut self, _report: &[u8; REPORT_LEN]) -> Result<(), TransportError> {
        self.queued = Some(build_reply(Status::Ok, 0x02, 0x02, 0x01, 0x81, &[0x01, 0x80]));
        Ok(())
    }
    fn get_feature(&mut self) -> Result<[u8; REPORT_LEN], TransportError> {
        Ok(self.queued.take().unwrap_or([0; REPORT_LEN]))
    }
}

#[test]
fn reply_for_another_command_is_rejected() {
    let mut dev = LamzuDevice::new(WrongEcho { queued: None }, RateFamily::Wireless8k)
        .with_settle(Duration::ZERO);
    assert_eq!(
        dev.read_polling_rate(),
        Err(DeviceError::EchoMismatch { want_page: 0x01, want_cmd: 0x80, got_page: 0x01, got_cmd: 0x81 })
    );
    assert_eq!(dev.confirmed_hz(), None);
}

#[test]
fn reads_battery_percent_and_charging_flag() {
    use mouse_smart_polyrate::hardware::device::Battery;
    let mut mock = MockTransport::with_code(0x80);
    mock.battery = Some((0, 87));
    let mut dev = LamzuDevice::new(mock, RateFamily::Wireless8k).with_settle(Duration::ZERO);
    assert_eq!(dev.read_battery(), Ok(Battery { percent: 87, charging: false }));
}

#[test]
fn battery_over_100_is_rejected() {
    let mut mock = MockTransport::with_code(0x80);
    mock.battery = Some((0, 250));
    let mut dev = LamzuDevice::new(mock, RateFamily::Wireless8k).with_settle(Duration::ZERO);
    assert!(dev.read_battery().is_err());
}
