use super::Stage;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    OwnerAlreadyClaimed,
    WrongStage { actual: Stage },
    StaleBinding,
    CallsInFlight,
    CounterExhausted,
}
