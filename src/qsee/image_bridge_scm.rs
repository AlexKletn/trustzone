use kernel::prelude::*;
use super::{
    image_bridge_handle::ImageBridgeHandle,
    image_bridge_request::ImageBridgeRequest,
    image_bridge_retire_error::ImageBridgeRetireError,
    registered_image_bridge::RegisteredImageBridge,
    resource::{DeletionError, HeldResource, RegistrationError, ResourceHold},
};

unsafe extern "C" {
    fn qcom_scm_shm_bridge_create(
        non_secure: u64,
        secure: u64,
        size_and_vm_count: u64,
        vmid: u64,
        handle: *mut u64,
    ) -> i32;
    fn qcom_scm_shm_bridge_delete_result(handle: u64, secure_result: *mut u64) -> i32;
}

/// # Safety
/// The owner owns the bridge. All bridge users have stopped, and SCM and DMA remain pinned
/// until removal is confirmed. A successful release_dma confirms that mappings were released.
/// On error, the owner retains the remaining resources.
pub(super) unsafe fn retire<R: ResourceHold>(
    bridge: &mut RegisteredImageBridge<R>,
    release_dma: impl FnOnce(&mut R) -> Result,
) -> core::result::Result<(), DeletionError<ImageBridgeRetireError>> {
    // SAFETY: The lifecycle model permits this call once no users can access the bridge.
    unsafe {
        let handle = bridge.handle.0;
        bridge.owner.delete_bridge(|resource| {
            let mut secure = 0;
            let status = qcom_scm_shm_bridge_delete_result(handle, &mut secure);
            if status != 0 {
                let error = if status < 0 { Error::from_errno(status) } else { EIO };
                return Err(ImageBridgeRetireError::Transport(error));
            }
            if secure != 0 {
                return Err(ImageBridgeRetireError::Secure(secure));
            }
            release_dma(resource).map_err(ImageBridgeRetireError::Dma)
        })
    }
}

/// # Safety
/// SCM and the DMA configuration remain valid until bridge removal is confirmed, even if the
/// reply is lost. The request describes the resource's range. The owner owns the whole range,
/// and the call may sleep.
pub(super) unsafe fn register<R: ResourceHold>(
    mut owner: HeldResource<R>,
    request: ImageBridgeRequest,
) -> core::result::Result<RegisteredImageBridge<R>, (RegistrationError<Error>, HeldResource<R>)> {
    // SAFETY: The owner pins the range before entering SCM and retains it if the reply is
    // lost.
    let result = unsafe {
        owner.register_bridge(|_| {
            let mut handle = 0;
            let result = qcom_scm_shm_bridge_create(
                request.non_secure,
                request.secure,
                request.size_and_vm_count,
                request.vmid,
                &mut handle,
            );
            match result {
                0 => Ok(ImageBridgeHandle(handle)),
                result if result < 0 => Err(Error::from_errno(result)),
                _ => Err(EIO),
            }
        })
    };
    match result {
        Ok(handle) => Ok(RegisteredImageBridge { owner, handle }),
        Err(error) => Err((error, owner)),
    }
}
