use core::{ffi::c_int, slice};
use kernel::{bindings, prelude::*};

use super::{invoke_parameters, session_context};

const COMMAND_IN_REQUEST: u32 = 0;

pub(super) unsafe extern "C" fn invoke(
    context: *mut bindings::tee_context,
    arg: *mut bindings::tee_ioctl_invoke_arg,
    params: *mut bindings::tee_param,
) -> c_int {
    // SAFETY: TEE core keeps the argument and the parameter array alive for the callback.
    let request = unsafe { &*arg };
    let count = request.num_params as usize;
    if request.func != COMMAND_IN_REQUEST || !(2..=invoke_parameters::MAX_PARAMS).contains(&count) {
        return EINVAL.to_errno();
    }
    let params = unsafe { slice::from_raw_parts(params, count) };
    // SAFETY: TEE core holds the context and memref references.
    match unsafe { session_context::invoke(context, request.session, params) } {
        Ok(()) => {
            // SAFETY: TEE core supplied a mutable local argument.
            unsafe {
                (*arg).ret = 0;
                (*arg).ret_origin = 0;
            }
            0
        }
        Err(error) => error.to_errno(),
    }
}
