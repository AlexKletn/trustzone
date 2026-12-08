use crate::{dispatch::RetainedBuffers, lifecycle::ModuleLease};
use super::LoadTicket;

#[derive(Debug)]
#[must_use]
pub(crate) struct LoadSubmitted<'a, B: RetainedBuffers, P: ModuleLease>(pub(super) LoadTicket<'a, B, P>);

impl<B: RetainedBuffers, P: ModuleLease> LoadSubmitted<'_, B, P> {
    pub(crate) fn image(&self) -> &B { &self.0.image }
}
