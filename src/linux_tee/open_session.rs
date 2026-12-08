use core::{ffi::c_int, ptr::NonNull};

use kernel::{bindings, prelude::*};

use super::{device_lease::DeviceLease, driver_data::DriverData, session_context};
use crate::{
    contract::{ApplicationCatalogError, ApplicationId},
    qsee::{ApplicationTarget, CallerAccess, ConfigurationError, DiagnosticMode},
};

pub(super) unsafe extern "C" fn open_session(
    context: *mut bindings::tee_context,
    arg: *mut bindings::tee_ioctl_open_session_arg,
    _: *mut bindings::tee_param,
) -> c_int {
    // SAFETY: TEE core holds the device and supplies a local copy of the argument for the
    // callback. Registration owns the configuration until the device is unregistered.
    let (device, data, request) = unsafe {
        let device = NonNull::new_unchecked((*context).teedev);
        (device, DriverData::from_context(context), &*arg)
    };
    if request.num_params != 0 {
        return EINVAL.to_errno();
    }
    let id = match ApplicationId::new(request.uuid) {
        Ok(id) => id,
        Err(_) => return EINVAL.to_errno(),
    };
    match data.configuration.authorize(id, CallerAccess::current()) {
        Ok(target) => {
            // SAFETY: The context holds a device reference for the callback.
            let lease = match unsafe { DeviceLease::acquire(device, &data.gate) } {
                Ok(lease) => lease,
                Err(error) => return error.to_errno(),
            };
            if matches!(
                data.diagnostic,
                DiagnosticMode::Disabled | DiagnosticMode::Session
            ) {
                if !DiagnosticMode::supports_session_lifecycle()
                    || (matches!(data.diagnostic, DiagnosticMode::Disabled)
                        && matches!(target, ApplicationTarget::Resident(_)))
                {
                    return -(bindings::EOPNOTSUPP as c_int);
                }
                // SAFETY: The callback pins the module. The selected boot profile
                // gives this module exclusive ownership of firmware targets.
                let Some(module) = (unsafe { crate::lifecycle::KernelLease::acquire() }) else {
                    return ENODEV.to_errno();
                };
                let session =
                    match unsafe { session_context::start(context, data, target, (lease, module)) }
                    {
                        Ok(session) => session,
                        Err(error) => return error.to_errno(),
                    };
                // SAFETY: TEE core supplied a mutable local argument.
                unsafe {
                    (*arg).session = session;
                    (*arg).ret = 0;
                    (*arg).ret_origin = 0;
                }
                return 0;
            }
            if matches!(target, ApplicationTarget::Firmware { .. }) {
                let result = match data.diagnostic {
                    // SAFETY: Unbind waits for the TEE reference to be released before
                    // detaching CMA.
                    DiagnosticMode::Prepare => unsafe {
                        data.attachment.diagnose_image(target, lease)
                    },
                    DiagnosticMode::Bridge | DiagnosticMode::Application => {
                        // SAFETY: The module is pinned during the callback.
                        let Some(module) = (unsafe { crate::lifecycle::KernelLease::acquire() })
                        else {
                            return ENODEV.to_errno();
                        };
                        // SAFETY: This mode is for a static boot profile. If the outcome is
                        // unknown, the resource retains its TEE and module references.
                        unsafe {
                            data.attachment.diagnose_bridge(
                                target,
                                (lease, module),
                                data.diagnostic,
                            )
                        }
                    }
                    DiagnosticMode::Disabled | DiagnosticMode::Session => return EINVAL.to_errno(),
                };
                if let Err(error) = result {
                    return error.to_errno();
                }
            }
            -(bindings::EOPNOTSUPP as c_int)
        }
        Err(ConfigurationError::AccessDenied) => EACCES.to_errno(),
        Err(ConfigurationError::Catalog(ApplicationCatalogError::UnknownId)) => ENOENT.to_errno(),
        Err(_) => EINVAL.to_errno(),
    }
}
