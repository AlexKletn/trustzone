// SPDX-License-Identifier: GPL-2.0
//! Preparation and retention of the image of the trusted application and its SHM bridge.

use core::{
    mem::ManuallyDrop,
    ptr::NonNull,
};
use kernel::{bindings, prelude::*};

use crate::{
    cma::{ImagePool, MappedImage, PrepareError},
    firmware,
    firmware_source::FirmwareSource,
    bridge::Bridge,
    image::ImageLengths,
    image_gate::ImageGate,
};

const PAGE_SIZE: usize = 4096;
const READ_WRITE: u64 = 0x6;
const ONE_VM: u64 = 1 << 9;
const HLOS_VMID: u64 = 0x3;

unsafe extern "C" {
    fn qcom_scm_shm_bridge_create(ns: u64, secure: u64, size: u64, vmid: u64, handle: *mut u64) -> i32;
}

/// The bridge and display are held until turned off, even if the owner is lost.
pub(crate) struct BridgedImage {
    image: ManuallyDrop<MappedImage>,
    _bridge: Bridge,
}

impl BridgedImage {
    pub(crate) fn physical_address(&self) -> u64 { self.image.physical_address() }
    pub(crate) fn lengths(&self) -> ImageLengths { self.image.lengths() }
}

/// It builds an image from firmware, prepares DMA and registers the SHM bridge.
///
/// # Safety
/// The DMA device and its configuration survive any TZ calls, including an uncertain SCM
/// result; the firmware boot device is valid until the function returns. The terms
/// `prepare_exclusive_image` and `map_for_device` are met; the pool pages do not cross the
/// previous bridges. The SCM is ready, the bridge result contract is confirmed for the
/// firmware being executed, and the call is executed in a sleeper context. Global exclusive TA
/// ownership and module lifetime provides a caller; this feature does not set them. For each
/// potentially intersecting set of resources, the same gate is used, which lives until the
/// termination of possible TZ calls.
pub(crate) unsafe fn prepare<S: FirmwareSource>(gate: &'static ImageGate, firmware_device: NonNull<bindings::device>, dma_device: NonNull<bindings::device>, pool: &ImagePool, source: &S) -> Result<BridgedImage> {
    let attempt = gate.begin().ok_or(EBUSY)?;
    // SAFETY: The device and acceptable context guarantee the caller.
    unsafe { firmware::with_image(firmware_device.as_ptr(), source, |metadata, parts, _| {
        // SAFETY: The exclusivity of the pages and the context ensures the call.
        let image = pool.prepare_exclusive_image(metadata, parts).map_err(|error| match error {
            PrepareError::Memory(error) => error,
            PrepareError::Image(_) => EINVAL,
        })?;
        // SAFETY: The DMA device and its immutable configuration are guaranteed to call.
        let image = image.map_for_device(dma_device).map_err(|(error, _image)| error)?;
        let physical = image.physical_address();
        let size = image.allocation_size();
        if physical == 0 || physical & (PAGE_SIZE as u64 - 1) != 0 || size == 0
            || size & (PAGE_SIZE - 1) != 0 || physical.checked_add(size as u64).is_none()
        {
            // SAFETY: Before SCM, the image was not transmitted to anyone, the device is
            // alive.
            drop(image.finish());
            return Err(EINVAL);
        }
        // Once logged into SCM, even a refusal can hide a living bridge. Neither the DMA, nor
        // the pages, nor the device’s link are returned to the kernel.
        let image = ManuallyDrop::new(image);
        attempt.expose();
        let mut handle = 0u64;
        let status = qcom_scm_shm_bridge_create(physical | READ_WRITE, physical | READ_WRITE,
            size as u64 | ONE_VM, HLOS_VMID, &mut handle);
        if status != 0 { return Err(Error::from_errno(if status < 0 { status } else { -5 })); }
        Ok(BridgedImage { image, _bridge: Bridge::registered(handle) })
    }) }
}
