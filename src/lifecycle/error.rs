#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Error {
    Capacity,
    Allocation,
    DuplicateApplication,
    ForeignApplication,
    StaleApplication,
    GenerationExhausted,
    UnboundFile,
    AlreadyBoundFile,
    Session(crate::sessions::Error),
}
