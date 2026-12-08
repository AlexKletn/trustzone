#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Error {
    AlreadyClaimed,
    WrongStage,
    CallsInFlight,
    #[cfg(test)]
    CounterExhausted,
    #[cfg(test)]
    ForeignCall,
}
