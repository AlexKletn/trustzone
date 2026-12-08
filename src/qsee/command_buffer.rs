use core::{ffi::c_void, ptr::NonNull};
use kernel::{bindings, prelude::*};

const MAX_COMMAND_BYTES: usize = 1024 * 1024;

unsafe extern "C" {
    fn qcom_scm_get_tzmem_pool() -> *mut c_void;
    fn qcom_tzmem_alloc(pool: *mut c_void, size: usize, flags: u32) -> *mut c_void;
    fn qcom_tzmem_free(pointer: *mut c_void);
    fn qcom_tzmem_to_phys(pointer: *mut c_void) -> u64;
}

pub(super) struct CommandBuffer {
    pointer: NonNull<u8>,
    physical: u64,
    length: usize,
}

impl CommandBuffer {
    /// # Safety
    /// SCM and its pool remain available until the buffer is dropped. Allocation and release
    /// must run in a context that can sleep.
    pub(super) unsafe fn allocate(length: usize) -> Result<Self> {
        if length == 0 || length > MAX_COMMAND_BYTES {
            return Err(E2BIG);
        }
        let pool = NonNull::new(unsafe { qcom_scm_get_tzmem_pool() }).ok_or(ENODEV)?;
        // SAFETY: SCM is held by the caller. Pool belongs to SCM.
        let pointer = NonNull::new(
            unsafe { qcom_tzmem_alloc(pool.as_ptr(), length, bindings::GFP_KERNEL) }.cast::<u8>(),
        )
        .ok_or(ENOMEM)?;
        let physical = unsafe { qcom_tzmem_to_phys(pointer.as_ptr().cast()) };
        let mut buffer = Self {
            pointer,
            physical,
            length,
        };
        if physical == 0 {
            return Err(EIO);
        }
        buffer.bytes_mut().fill(0);
        Ok(buffer)
    }

    pub(super) fn physical_at(&self, offset: usize) -> Result<u64> {
        if offset >= self.length {
            return Err(ERANGE);
        }
        self.physical.checked_add(offset as u64).ok_or(ERANGE)
    }

    pub(super) fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: The buffer is owned by the CPU prior to publication.
        unsafe { core::slice::from_raw_parts_mut(self.pointer.as_ptr(), self.length) }
    }
}

impl Drop for CommandBuffer {
    fn drop(&mut self) {
        // SAFETY: The prepared buffer has not yet been published for TA.
        for byte in self.bytes_mut() {
            unsafe { core::ptr::write_volatile(byte, 0) };
        }
        core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
        unsafe { qcom_tzmem_free(self.pointer.as_ptr().cast()) };
    }
}
