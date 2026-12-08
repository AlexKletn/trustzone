#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TransportResult<R, E> {
    NotSubmitted(E),
    Completed(R),
    Unknown(E),
}
