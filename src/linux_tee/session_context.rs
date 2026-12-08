use core::{ffi::c_int, pin::Pin};
use kernel::{alloc::KBox, bindings, prelude::*, sync::Mutex};

use super::{
    device_lease::DeviceLease, driver_data::DriverData, registered_session::RegisteredSession,
};
use crate::{lifecycle::KernelLease, qsee::ApplicationTarget};

type Context = Pin<KBox<Mutex<SessionContext>>>;

struct SessionContext {
    next: u32,
    live: Option<RegisteredSession>,
    closing: bool,
}

/// # Safety
/// TEE core holds the context allocated by the open callback.
unsafe fn state<'a>(context: *mut bindings::tee_context) -> &'a Mutex<SessionContext> {
    unsafe { &*(*context).data.cast::<Context>() }
        .as_ref()
        .get_ref()
}

pub(super) unsafe extern "C" fn open(context: *mut bindings::tee_context) -> c_int {
    match allocate() {
        Ok(slot) => {
            // SAFETY: The context is still unpublished. The release callback will take
            // ownership of the allocation.
            unsafe { (*context).data = KBox::into_raw(slot).cast() };
            0
        }
        Err(error) => error.to_errno(),
    }
}

fn allocate() -> Result<KBox<Context>> {
    let initial = SessionContext {
        next: 1,
        live: None,
        closing: false,
    };
    let state = KBox::pin_init(kernel::new_mutex!(initial), GFP_KERNEL)?;
    Ok(KBox::new(state, GFP_KERNEL)?)
}

/// # Safety
/// TEE core holds the context. The boot profile excludes conflicting TA loaders and keeps
/// SCM available until the session is closed.
pub(super) unsafe fn start(
    context: *mut bindings::tee_context,
    driver: &DriverData,
    target: &ApplicationTarget,
    lease: (DeviceLease, KernelLease),
) -> Result<u32> {
    let mut state = unsafe { state(context) }.lock();
    if state.closing {
        return Err(ENODEV);
    }
    if state.live.is_some() {
        return Err(EBUSY);
    }
    let session = state.next;
    let next = session.checked_add(1).ok_or(EOVERFLOW)?;
    let gate = driver.scm_gate.lock();
    gate.admit()?;
    let mut book = driver.sessions.lock();
    let target =
        unsafe { crate::qsee::SessionApplication::open(&driver.attachment, target, lease) }?;
    let registered = unsafe { RegisteredSession::publish(session, target, &mut book) }?;
    state.next = next;
    state.live = Some(registered);
    Ok(session)
}

pub(super) unsafe extern "C" fn close_session(
    context: *mut bindings::tee_context,
    session: u32,
) -> c_int {
    let mut state = unsafe { state(context) }.lock();
    if !state
        .live
        .as_ref()
        .is_some_and(|active| active.id == session)
    {
        return ENOENT.to_errno();
    }
    // SAFETY: The mutex serializes closure with INVOKE. The registry accounts for calls with
    // unconfirmed completion.
    match unsafe { stop(context, &mut state) } {
        Ok(()) => 0,
        Err(error) => error.to_errno(),
    }
}

/// # Safety
/// TEE core holds the context and all memref references until this callback returns.
pub(super) unsafe fn invoke(
    context: *mut bindings::tee_context,
    session: u32,
    params: &[bindings::tee_param],
) -> Result {
    let state = unsafe { state(context) }.lock();
    let active = state
        .live
        .as_ref()
        .filter(|active| active.id == session)
        .ok_or(ENOENT)?;
    if !unsafe { bindings::capable(bindings::CAP_SYS_ADMIN as i32) } {
        return Err(EACCES);
    }
    let parsed = unsafe { super::invoke_parameters::InvokeParameters::parse(params) }?;
    let driver = unsafe { DriverData::from_context(context) };
    let mut gate = driver.scm_gate.lock();
    gate.admit()?;
    // SAFETY: The session keeps SCM attached until closure. The mutex keeps the session alive.
    let command = unsafe { parsed.prepare_command() }?;
    let mut command = unsafe { active.invoke(&driver.sessions, &mut gate, command) }?;
    drop(gate);
    parsed.copy_output(&mut command)
}

pub(super) unsafe extern "C" fn close_context(context: *mut bindings::tee_context) {
    let mut state = unsafe { state(context) }.lock();
    state.closing = true;
    // SAFETY: The mutex serializes closure with INVOKE. The registry accounts for calls with
    // unconfirmed completion.
    if let Err(error) = unsafe { stop(context, &mut state) } {
        pr_err!("trustzone: QSEE session cleanup failed: {:?}\n", error);
    }
}

pub(super) unsafe extern "C" fn release(context: *mut bindings::tee_context) {
    // SAFETY: This is TEE core's final callback. The pointer came from the allocation in open.
    unsafe { close_context(context) };
    drop(unsafe { KBox::from_raw((*context).data.cast::<Context>()) });
}

/// # Safety
/// All commands have completed, and access to the context is serialized.
unsafe fn stop(context: *mut bindings::tee_context, state: &mut SessionContext) -> Result {
    if let Some(session) = state.live.take() {
        let driver = unsafe { DriverData::from_context(context) };
        let mut gate = driver.scm_gate.lock();
        if let Err(error) = gate.admit() {
            core::mem::forget(session);
            return Err(error);
        }
        if let Err(error) = unsafe { session.close(&mut driver.sessions.lock()) } {
            gate.fence();
            return Err(error);
        }
    }
    Ok(())
}
