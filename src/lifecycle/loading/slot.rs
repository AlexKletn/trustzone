use crate::core::ApplicationKind;
use super::LoadStage;

#[derive(Clone, Copy)]
pub(super) struct LoadSlot {
    pub(super) kind: ApplicationKind,
    pub(super) serial: u64,
    pub(super) stage: LoadStage,
}
