use crate::{dispatch::RetainedBuffers, lifecycle::ModuleLease};
use super::LoadTicket;

#[derive(Debug)]
#[must_use]
pub(crate) struct LoadUnknown<'a, B: RetainedBuffers, P: ModuleLease> {
    pub(super) _ticket: LoadTicket<'a, B, P>,
}
