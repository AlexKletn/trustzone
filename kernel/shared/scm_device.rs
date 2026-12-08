// SPDX-License-Identifier: GPL-2.0
//! SCM device as the owner of coherent memory.

use core::{ffi::CStr, ptr::{self, NonNull}};
use kernel::{
    bindings,
    device::{Bound, Device},
    dma::Coherent,
    prelude::*,
    sync::aref::ARef,
};

unsafe extern "C" {
    fn of_find_compatible_node(
        from: *mut core::ffi::c_void,
        node_type: *const core::ffi::c_char,
        compatible: *const core::ffi::c_char,
    ) -> *mut core::ffi::c_void;
    fn of_find_device_by_node(node: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn of_node_put(node: *mut core::ffi::c_void);
    fn put_device(device: *mut core::ffi::c_void);
    fn qcom_scm_is_available() -> bool;
    fn is_vmalloc_addr(address: *const core::ffi::c_void) -> bool;
    fn vmalloc_to_pfn(address: *const core::ffi::c_void) -> usize;
}

/// The link to the platform device does not cancel the release of devres when uncoupled. The
/// anchoring time provides a caller, not this reference.
pub(crate) struct ScmDevice(ARef<Device>);

impl ScmDevice {
    /// # Safety
    /// Throughout the lifetime of the result, SCM firmware device must remain tied to its
    /// driver; its resources and DMA configuration must not change. Transmitted compatible
    /// must denote this SCM device; the ARef reference alone does not guarantee the retention
    /// of the driver binding.
    pub(crate) unsafe fn acquire(compatible: &CStr) -> Result<Self> {
        // SAFETY: The call only checks the readiness of the published SCM.
        if !unsafe { qcom_scm_is_available() } {
            return Err(kernel::error::code::ENODEV);
        }
        // SAFETY: The C-line is static, the first node found returns with ref.
        let node = unsafe { of_find_compatible_node(ptr::null_mut(), ptr::null(), compatible.as_ptr()) };
        if node.is_null() {
            return Err(kernel::error::code::ENODEV);
        }
        // SAFETY: Node is held by reference to of_node_put.
        let platform = unsafe { of_find_device_by_node(node) };
        unsafe { of_node_put(node) };
        if platform.is_null() {
            return Err(kernel::error::code::ENODEV);
        }
        // SAFETY: Of_find_device_by_node returned the link to platform_device.
        let device = unsafe { &raw mut (*platform.cast::<bindings::platform_device>()).dev };
        // SAFETY: The search link holds the device during get_device.
        let owner = unsafe { Device::get_device(device) };
        // SAFETY: Return the original search link, ARef leaves its own.
        unsafe { put_device(device.cast()) };
        Ok(Self(owner))
    }

    pub(crate) fn bound(&self) -> &Device<Bound> {
        // SAFETY: The immutable binding is guaranteed by the calling acquire.
        unsafe { self.0.as_bound() }
    }

    pub(crate) fn raw(&self) -> NonNull<bindings::device> {
        // Device<Bound> has a transparent struct device layout and is held by ARef.
        let device = self.bound() as *const Device<Bound> as *mut bindings::device;
        // SAFETY: The link bound cannot be zero.
        unsafe { NonNull::new_unchecked(device) }
    }

    /// Stores a separate device link along with the DMA area.
    pub(crate) fn guard(&self) -> ARef<Device> {
        self.0.clone()
    }

    /// Verifies the DMA address of each page with its CPU display.
    pub(crate) fn physical(memory: &Coherent<[u8]>) -> Result<u64> {
        let base = memory.as_mut_ptr() as *mut u8 as usize;
        let size = memory.size();
        let address = memory.dma_handle() as u64;
        let page_size = bindings::PAGE_SIZE as usize;
        let matches = crate::dma_pages::matches(base, size, address, page_size, |virtual_address| {
            let page = virtual_address as *const core::ffi::c_void;
            // SAFETY: Coherent retains the mapping throughout the inspection.
            if !unsafe { is_vmalloc_addr(page) } {
                return None;
            }
            // SAFETY: The address belongs to the mapping of the verified Coherent.
            let pfn = unsafe { vmalloc_to_pfn(page) } as u64;
            pfn.checked_mul(page_size as u64)
        });
        if !matches {
            return Err(kernel::error::code::EINVAL);
        }
        Ok(address)
    }
}
