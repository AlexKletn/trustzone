#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LoadError {
    AlreadyClaimed,
    Capacity,
    Duplicate,
    Exhausted,
    Foreign,
    Stale,
    WrongStage,
    Publication(crate::lifecycle::Error),
}
