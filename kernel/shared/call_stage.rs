#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Ready,
    Prepared,
    Submitted,
    Observed,
    Poisoned,
}
