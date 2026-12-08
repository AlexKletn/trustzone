#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Prepare,
    Submit,
    Observe,
    Deliver,
    AbortBeforeSubmit,
    Uncertain,
}
