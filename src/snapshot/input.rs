use core::{
    ptr::NonNull,
    sync::atomic::{AtomicU8, Ordering},
};
use kernel::{
    alloc::{KVVec, flags::GFP_KERNEL},
    prelude::*,
};

pub(crate) struct InputSnapshot(KVVec<u8>);

impl InputSnapshot {
    /// # Safety
    /// The range is mapped as normal memory, supports atomic byte reads, and remains pinned
    /// for the entire copy.
    pub(crate) unsafe fn copy_from_shared(source: NonNull<u8>, length: usize) -> Result<Self> {
        let mut bytes = KVVec::with_capacity(length, GFP_KERNEL)?;
        bytes.resize(length, 0, GFP_KERNEL)?;
        for (index, byte) in bytes.iter_mut().enumerate() {
            // SAFETY: The shared buffer can change through another mapping.
            *byte =
                unsafe { AtomicU8::from_ptr(source.as_ptr().add(index)) }.load(Ordering::Relaxed);
        }
        Ok(Self(bytes))
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for InputSnapshot {
    fn drop(&mut self) {
        for byte in self.0.iter_mut() {
            unsafe { core::ptr::write_volatile(byte, 0) };
        }
        core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
    }
}
