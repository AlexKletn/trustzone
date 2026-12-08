use crate::{lifecycle::{self, ModuleLease, PinnedCall}, qsee::resource};

#[derive(Debug)]
pub(crate) enum JointAdmissionError<'a, P: ModuleLease> {
    LeaseUnavailable,
    Application(lifecycle::Error),
    Resource(resource::Error),
    Rollback { resource: resource::Error, application: lifecycle::Error, pinned: PinnedCall<'a, P> },
}
