use core::ffi::{c_char, c_void, CStr};

use crate::{image_owner::BridgedImage, scm_layout::{self, Region}, tzmem::Exposed};

unsafe extern "C" {
    fn qcom_scm_qseecom_app_start(name: *const c_char, physical: u64, metadata: usize, image: usize, app_id: *mut u32) -> i32;
    fn qcom_scm_qseecom_app_send(app_id: u32, request: *mut c_void, request_len: usize, response: *mut c_void, response_len: usize) -> i32;
}

pub(crate) struct ObservedLoad {
    pub(crate) status: i32,
    pub(crate) app_id: u32,
}

/// # Safety
/// The caller provides admission and saves the DMA and bridge until proven stopping of all TZ
/// calls, including the unknown outcome of SCM.
pub(crate) unsafe fn load(image: &BridgedImage, name: &CStr) -> ObservedLoad {
    let lengths = image.lengths();
    let mut app_id = 0;
    let status = unsafe {
        qcom_scm_qseecom_app_start(name.as_ptr(), image.physical_address(), lengths.metadata as usize, lengths.image as usize, &mut app_id)
    };
    ObservedLoad { status, app_id }
}

pub(crate) enum SendResult {
    Invalid,
    Observed(i32),
}

/// # Safety
/// The caller ensures the acceptance, synchronization of the CPU and TA and the preservation
/// of the areas until the proven stop of all calls. The SCM code doesn't confirm it.
pub(crate) unsafe fn send(app_id: u32, request: &Exposed, request_len: usize, response: &Exposed, response_len: usize) -> SendResult {
    if app_id == 0 {
        return SendResult::Invalid;
    }
    let (request_pointer, request_physical, request_capacity) = unsafe { request.addresses() };
    let (response_pointer, response_physical, response_capacity) = unsafe { response.addresses() };
    let request_region = Region { virtual_address: request_pointer as usize, physical_address: request_physical, capacity: request_capacity, length: request_len };
    let response_region = Region { virtual_address: response_pointer as usize, physical_address: response_physical, capacity: response_capacity, length: response_len };
    if !scm_layout::valid_pair(request_region, response_region) {
        return SendResult::Invalid;
    }
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) };
    let status = unsafe { qcom_scm_qseecom_app_send(app_id, request_pointer, request_len, response_pointer, response_len) };
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) };
    SendResult::Observed(status)
}
