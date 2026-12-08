use core::{
    ptr::{self, NonNull},
    slice,
};

use kernel::{bindings, error::to_result, prelude::*};

const PROFILE: &core::ffi::CStr = c"trustzone/qsee.conf";

pub(super) struct FirmwareFile(NonNull<bindings::firmware>);

impl FirmwareFile {
    pub(super) fn load() -> Result<Self> {
        let mut firmware = ptr::null();
        // SAFETY: The request is synchronous, accepts a NULL device, and returns a reference
        // owned by the caller on success.
        to_result(unsafe {
            bindings::request_firmware_direct(&mut firmware, PROFILE.as_ptr(), ptr::null_mut())
        })?;
        NonNull::new(firmware.cast_mut()).map(Self).ok_or(EIO)
    }

    pub(super) fn bytes(&self) -> &[u8] {
        // SAFETY: The link to firmware is retained for the duration of borrowing.
        let firmware = unsafe { self.0.as_ref() };
        if firmware.size == 0 {
            return &[];
        }
        // SAFETY: A successful request guarantees an immutable buffer of specified length.
        unsafe { slice::from_raw_parts(firmware.data, firmware.size) }
    }
}

impl Drop for FirmwareFile {
    fn drop(&mut self) {
        // SAFETY: The object owns a single link returned by the firmware loader.
        unsafe { bindings::release_firmware(self.0.as_ptr()) };
    }
}
