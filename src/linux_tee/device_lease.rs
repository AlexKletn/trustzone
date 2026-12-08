use core::ptr::NonNull;
use kernel::{bindings, prelude::*};
use super::admission_gate::AdmissionGate;

#[must_use]
pub(super) struct DeviceLease(NonNull<bindings::tee_device>);

impl DeviceLease {
    /// # Safety
    /// The caller holds a valid TEE reference until this call returns.
    pub(super) unsafe fn acquire(
        device: NonNull<bindings::tee_device>,
        gate: &AdmissionGate,
    ) -> Result<Self> {
        if !unsafe { bindings::tee_device_get(device.as_ptr()) } {
            return Err(ENODEV);
        }
        let lease = Self(device);
        if !gate.admit() {
            return Err(ENODEV);
        }
        Ok(lease)
    }
}

impl Drop for DeviceLease {
    fn drop(&mut self) {
        // SAFETY: This object owns exactly one Linux TEE reference.
        unsafe { bindings::tee_device_put(self.0.as_ptr()) };
    }
}
