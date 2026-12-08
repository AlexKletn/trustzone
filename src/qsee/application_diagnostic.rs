use core::{ffi::c_char, num::NonZeroU32};
use kernel::{error::to_result, prelude::*};
use crate::image::ImageLengths;
use super::{ResidentName, running_application::RunningApplication};

unsafe extern "C" {
    fn qcom_scm_qseecom_app_get_id(name: *const c_char, id: *mut u32) -> i32;
    fn qcom_scm_qseecom_app_start(name: *const c_char, physical: u64, metadata: usize, image: usize, id: *mut u32) -> i32;
    fn qcom_scm_qseecom_app_shutdown(id: u32) -> i32;
}

/// # Safety
/// The caller keeps SCM and the image bridge alive. Other TA loaders are stopped. If an error
/// occurs after entering SCM, the resource remains pinned.
pub(super) unsafe fn require_absent(name: &ResidentName) -> Result {
    let mut id = 0;
    let lookup = unsafe { qcom_scm_qseecom_app_get_id(name.as_c_str().as_ptr(), &mut id) };
    if lookup == 0 {
        return Err(EBUSY);
    }
    if lookup == ENOENT.to_errno() { Ok(()) } else { to_result(lookup) }
}

/// # Safety
/// SCM and the bridge are held. TA is excluded from parallel access.
pub(super) unsafe fn start(name: &ResidentName, physical: u64, lengths: ImageLengths) -> Result<RunningApplication> {
    let mut id = 0;
    to_result(unsafe {
        qcom_scm_qseecom_app_start(name.as_c_str().as_ptr(), physical, lengths.metadata as usize, lengths.image as usize, &mut id)
    })?;
    let id = NonZeroU32::new(id).ok_or(EIO)?;
    let mut observed = 0;
    let lookup = unsafe { qcom_scm_qseecom_app_get_id(name.as_c_str().as_ptr(), &mut observed) };
    match lookup {
        0 if observed == id.get() => {}
        status if status == ENOENT.to_errno() => {
            pr_info!("trustzone: QSEE diagnostic TA not visible by name after start\n");
        }
        _ => return Err(EIO),
    }
    pr_info!("trustzone: QSEE diagnostic TA started\n");
    Ok(RunningApplication::from_started(id))
}

/// # Safety
/// No TA commands are active. SCM and the bridge remain pinned until shutdown is confirmed.
pub(super) unsafe fn stop(name: &ResidentName, application: &RunningApplication) -> Result {
    to_result(unsafe { qcom_scm_qseecom_app_shutdown(application.id()) })?;
    let mut observed = 0;
    let result = unsafe { qcom_scm_qseecom_app_get_id(name.as_c_str().as_ptr(), &mut observed) };
    if result != ENOENT.to_errno() {
        return Err(EIO);
    }
    pr_info!("trustzone: QSEE diagnostic TA shutdown confirmed by SCM\n");
    Ok(())
}
