use crate::{lifecycle::{ModuleLease, PinnedCall}, qsee::resource};

#[must_use]
#[derive(Debug)]
pub(crate) struct JointTicket<'a, P: ModuleLease> {
    pub(super) application: PinnedCall<'a, P>,
    pub(super) resource: Option<resource::Call<'a>>,
}
