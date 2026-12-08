use super::Error;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum CreateError<E> {
    Ownership(Error),
    Prepare(E),
}
