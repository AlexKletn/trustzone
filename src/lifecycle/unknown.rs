use core::mem::ManuallyDrop;
use super::{Call, Error};

#[must_use]
pub(crate) struct Unknown<'a, B> {
    pub(super) _call: ManuallyDrop<Call<'a>>,
    pub(super) _resources: ManuallyDrop<B>,
    pub(super) fence_error: Option<Error>,
}

impl<B> Unknown<'_, B> {
    pub(crate) fn fence_error(&self) -> Option<Error> { self.fence_error }
}
