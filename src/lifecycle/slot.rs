use crate::{core::{ApplicationId, ApplicationKind}, sessions::Sessions};

pub(super) struct Slot<'a, const CONTEXTS: usize> {
    pub(super) sessions: Sessions<'a, CONTEXTS>,
    pub(super) identity: Option<(ApplicationKind, ApplicationId)>,
    pub(super) generation: u64,
}
