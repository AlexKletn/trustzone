use super::{ApplicationId, ApplicationKind, OwnerKey};
use core::num::NonZeroU64;

/// Linking an open context to a specific generation of the owner.
#[derive(Clone, Copy, Debug)]
pub struct Binding<'a> {
    pub(super) owner: &'a OwnerKey,
    pub(super) generation: NonZeroU64,
    pub(super) kind: ApplicationKind,
    pub(super) application: ApplicationId,
}

impl PartialEq for Binding<'_> {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.owner, other.owner)
            && self.generation == other.generation
            && self.kind == other.kind
            && self.application == other.application
    }
}
impl Eq for Binding<'_> {}

impl Binding<'_> {
    pub fn kind(self) -> ApplicationKind {
        self.kind
    }

    pub fn application(self) -> ApplicationId {
        self.application
    }
}
