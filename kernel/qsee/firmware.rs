// SPDX-License-Identifier: GPL-2.0
//! Verification of firmware parts through the regular kernel loader without starting the TA.

use core::{
    ptr::{self, NonNull},
    sync::atomic::{AtomicBool, Ordering},
};
use kernel::{bindings, prelude::*};

use crate::{firmware_source::FirmwareSource, image::{self, ImageLengths, Metadata}};

const SEGMENTS_LIMIT: usize = 99;
static READING: AtomicBool = AtomicBool::new(false);

/// Limits the simultaneous retention of firmware files to a single request.
pub(crate) struct ReaderSlot;

impl ReaderSlot {
    pub(crate) fn acquire() -> Option<Self> {
        READING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for ReaderSlot {
    fn drop(&mut self) {
        READING.store(false, Ordering::Release);
    }
}

struct Firmware(NonNull<bindings::firmware>);

impl Firmware {
    /// The file is read without a fallback to the user assistant.
    unsafe fn request(
        name: *const core::ffi::c_char,
        device: *mut bindings::device,
    ) -> Result<Self> {
        let mut value: *const bindings::firmware = ptr::null();
        // SAFETY: The name ends with zero, the device holds the caller.
        let error = unsafe { bindings::request_firmware_direct(&mut value, name, device) };
        if error != 0 {
            return Err(Error::from_errno(error));
        }
        Ok(Self(NonNull::new(value.cast_mut()).ok_or(EIO)?))
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: Before release_firmware, the buffer belongs to the bootloader and is
        // unchanged.
        let firmware = unsafe { self.0.as_ref() };
        if firmware.size == 0 {
            return &[];
        }
        // SAFETY: A successful request guarantees the size of valid bytes.
        unsafe { core::slice::from_raw_parts(firmware.data, firmware.size) }
    }
}

impl Drop for Firmware {
    fn drop(&mut self) {
        // SAFETY: The object is returned to request_firmware_direct once.
        unsafe { bindings::release_firmware(self.0.as_ptr()) };
    }
}

/// Checks metadata and all parts of the firmware without changing the device.
///
/// # Safety
/// `device` remains valid until this function returns. The call may sleep.
#[allow(dead_code)]
pub(crate) unsafe fn inspect(device: *mut bindings::device, source: &impl FirmwareSource) -> Result<ImageLengths> {
    // SAFETY: The device is valid and the current context allows sleeping.
    unsafe { with_image(device, source, |_, _, lengths| Ok(lengths)) }
}

/// Transmits the verified image to the handler while all parts are held by the loader.
///
/// # Safety
/// `device` remains valid until this function returns. The call may sleep. The callback
/// must not retain references to the metadata or image segments.
pub(crate) unsafe fn with_image<T>(
    device: *mut bindings::device,
    source: &impl FirmwareSource,
    use_image: impl FnOnce(&Metadata<'_>, &[Option<&[u8]>], ImageLengths) -> Result<T>,
) -> Result<T> {
    // The restriction should apply to the future download handler as long as it holds the
    // segments and prepares the image, not just for inspection.
    let _reader = ReaderSlot::acquire().ok_or(EBUSY)?;
    // SAFETY: The name is static, the device is held by the caller.
    let mdt = unsafe { Firmware::request(source.metadata().as_ptr(), device) }?;
    if mdt.bytes().len() > source.image_limit() {
        return Err(EFBIG);
    }
    let metadata = Metadata::parse(mdt.bytes()).map_err(|_| EINVAL)?;
    let count = metadata.segment_count();
    let mut parts: [Option<Firmware>; SEGMENTS_LIMIT] = core::array::from_fn(|_| None);
    let mut total = mdt.bytes().len();
    for (index, part) in parts.iter_mut().take(count).enumerate() {
        let mut name = [0u8; 64];
        source.segment(index, &mut name)?;
        let name = core::ffi::CStr::from_bytes_until_nul(&name).map_err(|_| EINVAL)?;
        if name.to_bytes().is_empty() { return Err(EINVAL); }
        // SAFETY: The array ends with zero, the device is held by the caller.
        let firmware = unsafe { Firmware::request(name.as_ptr(), device) }?;
        total = total.checked_add(firmware.bytes().len()).ok_or(EFBIG)?;
        if total > source.image_limit() {
            return Err(EFBIG);
        }
        *part = Some(firmware);
    }
    let mut slices: [Option<&[u8]>; SEGMENTS_LIMIT] = [None; SEGMENTS_LIMIT];
    for (index, part) in parts.iter().take(count).enumerate() {
        slices[index] = part.as_ref().map(Firmware::bytes);
    }
    // First, fully check the image: the handler should not receive either truncated segments
    // or an uncoordinated size.
    let lengths = image::measure(&metadata, &slices[..count]).map_err(|_| EINVAL)?;
    use_image(&metadata, &slices[..count], lengths)
}
