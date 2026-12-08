use super::Binding;

/// One-time resolution for a single context and application generation.
#[must_use]
#[derive(Debug)]
pub struct Authorization<'a> {
    pub(super) binding: Binding<'a>,
    pub(super) slot: usize,
    pub(super) serial: u64,
    pub(super) authorization_epoch: u64,
}
