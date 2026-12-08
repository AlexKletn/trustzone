use crate::core::OwnerKey;

#[derive(Debug)]
pub(crate) struct Application<'a> {
    pub(super) owner: &'a OwnerKey,
    pub(super) index: usize,
    pub(super) generation: u64,
}
