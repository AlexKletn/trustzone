use super::Error;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum DeletionError<E> {
    Ownership(Error),
    Unknown(E),
}
