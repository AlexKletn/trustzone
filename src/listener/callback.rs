// SPDX-License-Identifier: GPL-2.0
//! Possession of SCM request processor during the work of the Rust listener.

use core::{
    ffi::c_void,
    ptr::NonNull,
    sync::atomic::{AtomicBool, Ordering},
};

pub(crate) type Handler = unsafe extern "C" fn(u32) -> i32;
pub(crate) type Known = unsafe extern "C" fn(u32) -> bool;

unsafe extern "C" {
    fn try_module_get(module: *mut c_void) -> bool;
    fn module_put(module: *mut c_void);
    fn qcom_scm_qseecom_set_listener_handler(handler: Option<Handler>, known: Option<Known>);
}

// Protects only re-installation with this module. The lock does not detect other owners of
// SCM: the agreed transition provides a caller.
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Holds the callback code until clearly confirmed withdrawal.
pub(crate) struct Callback {
    module: NonNull<c_void>,
}

impl Callback {
    /// Installs handlers and holds their module.
    ///
    /// # Safety
    /// Caller provides the sole right to the global SCM slot for the entire duration of the
    /// registration and does not allow the installation of competing old setters. The handlers
    /// and their entire state are valid until ‘`retire`’. The call allows sleep and is not
    /// performed from the handler itself.
    pub(crate) unsafe fn install(
        module: NonNull<c_void>,
        handler: Handler,
        known: Known,
    ) -> Option<Self> {
        // SAFETY: The caller transmits the actual module with these functions.
        if !unsafe { try_module_get(module.as_ptr()) } {
            return None;
        }
        if INSTALLED
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            // SAFETY: Our link has not yet been submitted to Callback.
            unsafe { module_put(module.as_ptr()) };
            return None;
        }
        // SAFETY: Exclusive ownership of the global slot provides a challenging one.
        unsafe { qcom_scm_qseecom_set_listener_handler(Some(handler), Some(known)) };
        Some(Self { module })
    }

    /// Transfers the already owned slot to a new Rust-processor without an empty window.
    ///
    /// # Safety
    /// The caller remains the sole owner of SCM slot and prohibits other people's calls
    /// setter. The new processor and its data are fully ready before the call, are able to
    /// service all already registered buffers and are stored until the next switch or
    /// `retire`. All data of the previous processor is stored until the return of the setter,
    /// which is waiting for the current callback under the gate. This method does not register
    /// services, transfer ownership of their buffers, and does not prove that TZ has
    /// terminated access to previous areas. The call allows sleep and is not performed from
    /// the handler.
    pub(crate) unsafe fn replace(
        self,
        module: NonNull<c_void>,
        handler: Handler,
        known: Known,
    ) -> Result<Self, Self> {
        // SAFETY: The caller transmits the actual module of the new handler.
        if !unsafe { try_module_get(module.as_ptr()) } {
            return Err(self);
        }
        // SAFETY: Caller owns the slot and guarantees the availability of the new handler.
        // Setter switches a pair of callbacks under the gate and waits for previous calls.
        unsafe { qcom_scm_qseecom_set_listener_handler(Some(handler), Some(known)) };
        // SAFETY: After returning the setter, the old handler is no longer called; the new
        // module is already held by its own link.
        unsafe { module_put(self.module.as_ptr()) };
        Ok(Self { module })
    }

    /// Remove the callback after stopping new requests.
    ///
    /// # Safety
    /// The challenger is still the sole owner of SCM slot and has banned new registrations and
    /// enquiries. Not called from a callback; SCM setter is waiting for all current handlers.
    /// TZ buffers are not exempted by this.
    pub(crate) unsafe fn retire(self) {
        // SAFETY: See method contract; setter serialized with callback calls.
        unsafe { qcom_scm_qseecom_set_listener_handler(None, None) };
        INSTALLED.store(false, Ordering::Release);
        // SAFETY: The only link is transmitted when the install is successful.
        unsafe { module_put(self.module.as_ptr()) };
    }
}

// If the owner is lost, retain the global callback and module reference. An unknown outcome
// prohibits unloading code that SCM may still call.
