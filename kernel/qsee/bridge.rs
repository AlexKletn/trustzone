// SPDX-License-Identifier: GPL-2.0
//! Irreversible attempt to remove one confirmed SHM bridge.

use core::ffi::c_int;

unsafe extern "C" {
    fn qcom_scm_shm_bridge_delete_result(handle: u64, secure_result: *mut u64) -> c_int;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stage {
    Registered,
    DeleteUnknown,
    DeleteRejected(u64),
    Deleted,
}

/// It does not release memory even after the bridge has been removed.
pub(crate) struct Bridge {
    handle: u64,
    stage: Stage,
}

impl Bridge {
    /// It is called only after the confirmed registration of this handle.
    pub(crate) fn registered(handle: u64) -> Self {
        Self { handle, stage: Stage::Registered }
    }

    pub(crate) fn stage(&self) -> Stage { self.stage }

    /// # Safety
    /// The SCM is ready and able to sleep; the caller has a single record of the bridge and
    /// has stored it and all associated memory until the end of the call. The stopping of
    /// references to memory is confirmed separately; this method does not prove it.
    pub(crate) unsafe fn delete_once(&mut self) -> Stage {
        if self.stage != Stage::Registered { return self.stage; }
        // First, we fix the uncertainty: the repetition after the lost answer is not proven
        // idempotent.
        self.stage = Stage::DeleteUnknown;
        let mut secure = 0u64;
        let transport = unsafe { qcom_scm_shm_bridge_delete_result(self.handle, &mut secure) };
        if transport == 0 {
            self.stage = if secure == 0 { Stage::Deleted } else { Stage::DeleteRejected(secure) };
        }
        self.stage
    }
}
