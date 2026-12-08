use super::Binding;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Slot<'a> {
    pub(super) serial: u64,
    pub(super) binding: Option<Binding<'a>>,
    pub(super) authorization_epoch: Option<u64>,
}
