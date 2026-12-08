use core::{ffi::c_int, ptr::null_mut};
use kernel::{alloc::KBox, bindings, prelude::*};

const SHM_DYNAMIC: u32 = 1 << 0;

static OPERATIONS: bindings::tee_shm_pool_ops = bindings::tee_shm_pool_ops {
    alloc: Some(allocate),
    free: Some(free),
    destroy_pool: None,
};

unsafe extern "C" fn allocate(
    _: *mut bindings::tee_shm_pool,
    shm: *mut bindings::tee_shm,
    size: usize,
    alignment: usize,
) -> c_int {
    if size == 0 {
        return EINVAL.to_errno();
    }
    let page_size = bindings::PAGE_SIZE as usize;
    if size.checked_next_multiple_of(page_size).is_none_or(|rounded| rounded > isize::MAX as usize) {
        return EOVERFLOW.to_errno();
    }
    let result = unsafe { bindings::tee_dyn_shm_alloc_helper(shm, size, alignment, None) };
    if result == 0 {
        unsafe { (*shm).flags &= !SHM_DYNAMIC };
    }
    result
}

unsafe extern "C" fn free(_: *mut bindings::tee_shm_pool, shm: *mut bindings::tee_shm) {
    unsafe { bindings::tee_dyn_shm_free_helper(shm, None) };
}

pub(super) struct StagingPool(KBox<bindings::tee_shm_pool>);

impl StagingPool {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self(KBox::new(
            bindings::tee_shm_pool { ops: &OPERATIONS, private_data: null_mut() },
            GFP_KERNEL,
        )?))
    }

    pub(crate) fn as_ptr(&mut self) -> *mut bindings::tee_shm_pool {
        &mut *self.0
    }
}
