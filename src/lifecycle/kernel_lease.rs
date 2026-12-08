use core::ffi::c_void;
use super::ModuleLease;

unsafe extern "C" {
    fn try_module_get(module: *mut c_void) -> bool;
    fn module_put(module: *mut c_void);
}

pub(crate) struct KernelLease;

impl KernelLease {
    /// # Safety
    /// The module is already held for the duration of the call, for example, an open file.
    pub(crate) unsafe fn acquire() -> Option<Self> {
        if unsafe { try_module_get(crate::THIS_MODULE.as_ptr().cast()) } {
            Some(Self)
        } else {
            None
        }
    }
}

// SAFETY: Acquires the link of the current module, and Drop returns it.
unsafe impl ModuleLease for KernelLease {}

impl Drop for KernelLease {
    fn drop(&mut self) {
        unsafe { module_put(crate::THIS_MODULE.as_ptr().cast()) };
    }
}
