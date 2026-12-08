use super::{SelectionError, Transport};

pub(crate) fn parse(value: u32) -> Result<Transport, SelectionError> {
    match value {
        0 => Ok(Transport::Qsee),
        1 => Ok(Transport::Qtee),
        _ => Err(SelectionError::InvalidConfiguration),
    }
}
