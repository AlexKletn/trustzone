use crate::{lifecycle::Registry, qsee::resource::ResourceOwner};

/// # Safety
/// All intersecting resources and related books have a single owner, are serialized by a
/// single lock and live until proven termination of access.
pub(crate) unsafe trait JointState<'a, const APPLICATIONS: usize, const CONTEXTS: usize> {
    fn with_state<R>(&self, action: impl FnOnce(&mut Registry<'a, APPLICATIONS, CONTEXTS>, &mut ResourceOwner<'a>) -> R) -> R;
}
