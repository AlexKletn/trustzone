use core::{ffi::c_char, num::NonZeroU32};
use kernel::{error::to_result, prelude::*};

use super::{PreparedCommand, ResidentName};
use crate::core::{ApplicationId, ApplicationKind};

unsafe extern "C" {
    fn qcom_scm_qseecom_app_get_id(name: *const c_char, id: *mut u32) -> i32;
}

pub(super) fn lookup(name: &ResidentName) -> Result<NonZeroU32> {
    let mut id = 0;
    // SAFETY: The name is NUL-terminated and SCM writes to a live stack slot.
    let status = unsafe { qcom_scm_qseecom_app_get_id(name.as_c_str().as_ptr(), &mut id) };
    if status > 0 {
        return Err(EIO);
    }
    to_result(status)?;
    NonZeroU32::new(id).ok_or(EIO)
}

pub(super) struct ResidentApplication<L> {
    name: ResidentName,
    id: NonZeroU32,
    _lease: L,
}

impl<L> ResidentApplication<L> {
    pub(super) fn open(name: ResidentName, lease: L) -> Result<Self> {
        Ok(Self {
            id: lookup(&name)?,
            name,
            _lease: lease,
        })
    }

    pub(super) fn identity(&self) -> Result<(ApplicationKind, ApplicationId)> {
        let kind =
            ApplicationKind::from_bytes(self.name.as_c_str().to_bytes()).map_err(|_| EINVAL)?;
        Ok((kind, ApplicationId(self.id)))
    }

    pub(super) fn validate(&self) -> Result {
        if lookup(&self.name)? != self.id {
            return Err(ENOENT);
        }
        Ok(())
    }

    /// # Safety
    /// The externally managed TA must remain loaded throughout the call.
    /// The caller holds an admission ticket and retains buffers on error.
    pub(super) unsafe fn invoke(&self, command: &mut PreparedCommand) -> Result {
        unsafe { command.submit(self.id.get()) }
    }
}
