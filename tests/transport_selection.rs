#[path = "../src/transport/mod.rs"]
mod transport;

use transport::{Availability, SelectionError, Transport, select};
use transport::parse;

#[test]
fn configuration_rejects_unknown_transport() {
    assert_eq!(parse(0), Ok(Transport::Qsee));
    assert_eq!(parse(1), Ok(Transport::Qtee));
    assert_eq!(parse(2), Err(SelectionError::InvalidConfiguration));
}

#[test]
fn requested_transport_must_be_implemented_and_present() {
    assert_eq!(select(Transport::Qsee, Availability::Present), Ok(Transport::Qsee));
    assert_eq!(select(Transport::Qsee, Availability::Absent), Err(SelectionError::Unavailable));
    assert_eq!(select(Transport::Qtee, Availability::Present), Err(SelectionError::NotImplemented));
    assert_eq!(select(Transport::Qtee, Availability::Absent), Err(SelectionError::NotImplemented));
}
