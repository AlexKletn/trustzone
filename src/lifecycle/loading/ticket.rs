use core::mem::ManuallyDrop;
use crate::{dispatch::RetainedBuffers, lifecycle::ModuleLease};
use super::LoadKey;

#[derive(Debug)]
#[must_use]
pub(crate) struct LoadTicket<'a, B: RetainedBuffers, P: ModuleLease> {
    pub(super) key: &'a LoadKey,
    pub(super) index: usize,
    pub(super) serial: u64,
    pub(super) image: ManuallyDrop<B>,
    pub(super) pin: ManuallyDrop<P>,
}
