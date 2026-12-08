use crate::{dispatch::RetainedBuffers, lifecycle::{Application, ModuleLease}};
use super::LoadTicket;

#[derive(Debug)]
#[must_use]
pub(crate) struct LoadResident<'a, B: RetainedBuffers, P: ModuleLease> {
    pub(super) application: Application<'a>,
    pub(super) ticket: LoadTicket<'a, B, P>,
}

impl<'a, B: RetainedBuffers, P: ModuleLease> LoadResident<'a, B, P> {
    pub(crate) fn application(&self) -> &Application<'a> { &self.application }
}
