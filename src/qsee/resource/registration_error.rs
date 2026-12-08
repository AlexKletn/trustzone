use super::Error;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum RegistrationError<E> {
    Ownership(Error),
    Unknown(E),
}
