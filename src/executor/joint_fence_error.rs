use crate::{lifecycle, qsee::resource};

#[derive(Clone, Copy, Debug)]
pub(crate) struct JointFenceError {
    pub(crate) application: Option<lifecycle::Error>,
    pub(crate) resource: Option<resource::Error>,
}
