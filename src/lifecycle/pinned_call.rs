use core::mem::ManuallyDrop;
use super::{Call, ModuleLease};

#[derive(Debug)]
#[must_use]
pub(crate) struct PinnedCall<'a, P: ModuleLease> {
    pub(super) call: ManuallyDrop<Call<'a>>,
    pub(super) pin: ManuallyDrop<P>,
}

#[cfg(test)]
impl<'a, P: ModuleLease> PinnedCall<'a, P> {
    pub(crate) fn binding(&self) -> crate::core::Binding<'a> {
        self.call.ticket.binding()
    }
}
