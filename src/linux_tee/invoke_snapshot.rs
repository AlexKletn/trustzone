use crate::qsee::MAX_PATCHES;
use crate::snapshot::InputSnapshot;

pub(super) struct InvokeSnapshot {
    pub(super) request: InputSnapshot,
    pub(super) patches: [Option<(usize, InputSnapshot)>; MAX_PATCHES],
}
