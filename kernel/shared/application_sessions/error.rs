use super::core;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Owner(core::Error),
    Capacity,
    ContextExhausted,
    StaleContext,
    AlreadyBound,
    StaleAuthorization,
    AuthorizationExhausted,
}
