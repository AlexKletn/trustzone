#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LoadStage {
    Reserved,
    Submitted,
    Resident,
    Unknown,
}
