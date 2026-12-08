use core::mem::ManuallyDrop;
use super::{Error, ModuleLease, PinnedCall};

#[must_use]
pub(crate) struct PinnedUnknown<'a, B, P: ModuleLease> {
    pub(super) _call: PinnedCall<'a, P>,
    pub(super) _resources: ManuallyDrop<B>,
    pub(super) fence_error: Option<Error>,
}

impl<B, P: ModuleLease> PinnedUnknown<'_, B, P> {
    pub(crate) fn fence_error(&self) -> Option<Error> { self.fence_error }
}
