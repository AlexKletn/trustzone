use kernel::prelude::*;

use super::shared_memory::SharedMemory;
use crate::snapshot::InputSnapshot;

pub(super) struct InvokePatch<'a> {
    pub(super) offset: usize,
    pub(super) memory: SharedMemory<'a>,
}

impl InvokePatch<'_> {
    pub(super) fn snapshot(&self) -> Result<(usize, InputSnapshot)> {
        Ok((self.offset, self.memory.snapshot()?))
    }
}
