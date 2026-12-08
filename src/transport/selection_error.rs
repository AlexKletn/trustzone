#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SelectionError {
    InvalidConfiguration,
    NotImplemented,
    Unavailable,
}
