use super::{Availability, SelectionError, Transport};

pub(crate) fn select(transport: Transport, availability: Availability) -> Result<Transport, SelectionError> {
    match (transport, availability) {
        (Transport::Qtee, _) => Err(SelectionError::NotImplemented),
        (Transport::Qsee, Availability::Absent) => Err(SelectionError::Unavailable),
        (Transport::Qsee, Availability::Present) => Ok(Transport::Qsee),
    }
}
