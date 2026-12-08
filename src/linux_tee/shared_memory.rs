use core::{marker::PhantomData, ptr::NonNull, sync::atomic::{AtomicU8, Ordering}};
use kernel::{bindings, error::from_err_ptr, prelude::*};

use crate::snapshot::InputSnapshot;

const MAX_REGION_SIZE: usize = 1024 * 1024;

pub(super) struct SharedMemory<'a> {
    reference: bindings::tee_param_memref,
    _parameter: PhantomData<&'a bindings::tee_param>,
}

impl<'a> SharedMemory<'a> {
    /// # Safety
    /// TEE core holds the SHM references for the parameter's lifetime.
    pub(super) unsafe fn parse(param: &'a bindings::tee_param, expected: u32) -> Result<Self> {
        if param.attr != u64::from(expected) {
            return Err(EINVAL);
        }
        // SAFETY: The attr field identifies the union member. TEE core holds the SHM
        // reference.
        let reference = unsafe { param.u.memref };
        let memory = unsafe { reference.shm.as_ref() }.ok_or(EINVAL)?;
        if reference.size == 0
            || reference
                .shm_offs
                .checked_add(reference.size)
                .is_none_or(|end| end > memory.size)
        {
            return Err(EINVAL);
        }
        if reference.size > MAX_REGION_SIZE {
            return Err(E2BIG);
        }
        Ok(Self {
            reference,
            _parameter: PhantomData,
        })
    }

    pub(super) fn len(&self) -> usize {
        self.reference.size
    }

    pub(super) fn snapshot(&self) -> Result<InputSnapshot> {
        unsafe { InputSnapshot::copy_from_shared(self.address()?, self.len()) }
    }

    pub(super) fn copy_output(&self, output: &[u8]) -> Result {
        if output.len() != self.len() {
            return Err(EIO);
        }
        let destination = self.address()?;
        for (index, byte) in output.iter().copied().enumerate() {
            // SAFETY: The SHM reference keeps the entire validated byte range alive.
            unsafe { AtomicU8::from_ptr(destination.as_ptr().add(index)) }
                .store(byte, Ordering::Relaxed);
        }
        Ok(())
    }

    fn address(&self) -> Result<NonNull<u8>> {
        let reference = self.reference;
        // SAFETY: The range has been validated, and the TEE core reference keeps the mapping
        // alive.
        let address =
            from_err_ptr(unsafe { bindings::tee_shm_get_va(reference.shm, reference.shm_offs) })?;
        NonNull::new(address.cast()).ok_or(EIO)
    }
}
