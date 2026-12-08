use crate::{lifecycle, qsee::resource};

#[derive(Debug)]
pub(crate) enum JointFinishError {
    MissingResource,
    Resource(resource::Error),
    Application(lifecycle::Error),
}
