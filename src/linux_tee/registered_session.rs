use kernel::{prelude::*, sync::Mutex};

use super::{
    device_lease::DeviceLease,
    scm_gate::ScmGate,
    session_registry::{errno, SessionRegistry},
};
use crate::{
    lifecycle::{Application, FileContext, KernelLease},
    qsee::{PreparedCommand, SessionApplication},
};

type Target = SessionApplication<(DeviceLease, KernelLease)>;

pub(super) struct RegisteredSession {
    pub(super) id: u32,
    target: Target,
    application: Application<'static>,
    context: FileContext<'static>,
}

impl RegisteredSession {
    /// # Safety
    /// Calls are serialized with closure, and the client's authorization has been checked.
    pub(super) unsafe fn invoke(
        &self,
        book: &Mutex<SessionRegistry>,
        gate: &mut ScmGate,
        mut command: PreparedCommand,
    ) -> Result<PreparedCommand> {
        let pin = unsafe { KernelLease::acquire() }.ok_or(ENODEV)?;
        let ticket = self
            .context
            .admit_pinned(&mut book.lock(), pin)
            .map_err(errno)?;
        if let Err(error) = self.target.validate() {
            // SAFETY: Validation did not submit the command or expose its buffers.
            let mut book = book.lock();
            if let Err((finish_error, ticket)) = unsafe { book.finish_pinned(ticket) } {
                let _retained = unsafe { book.unknown_pinned(ticket, command) };
                return Err(errno(finish_error));
            }
            return Err(error);
        }
        // SAFETY: Admission has been granted, and the session and buffers remain alive.
        if let Err(error) = unsafe { self.target.invoke(&mut command) } {
            gate.fence();
            let retained = unsafe { book.lock().unknown_pinned(ticket, command) };
            pr_err!(
                "trustzone: QSEE invoke outcome unconfirmed: {:?}, fence: {:?}\n",
                error,
                retained.fence_error()
            );
            return Err(error);
        }
        // SAFETY: SCM completed the call, including any listener continuations.
        let mut book = book.lock();
        if let Err((error, ticket)) = unsafe { book.finish_pinned(ticket) } {
            gate.fence();
            let retained = unsafe { book.unknown_pinned(ticket, command) };
            pr_err!(
                "trustzone: QSEE invoke completion accounting failed: {:?}, fence: {:?}\n",
                error,
                retained.fence_error()
            );
            return Err(errno(error));
        }
        Ok(command)
    }

    /// # Safety
    /// Authorization has been checked. Registry access is serialized, and no external TA
    /// loaders are active.
    pub(super) unsafe fn publish(
        id: u32,
        target: Target,
        book: &mut SessionRegistry,
    ) -> Result<Self> {
        let published = target.identity().and_then(|(kind, id)| {
            // SAFETY: The target holds the TA binding and its transport lease.
            unsafe { book.publish(kind, id) }.map_err(errno)
        });
        let application = match published {
            Ok(application) => application,
            Err(error) => {
                unsafe { target.close() }?;
                return Err(error);
            }
        };
        let mut session = Self {
            id,
            target,
            application,
            context: FileContext::new(),
        };
        // SAFETY: The caller verified authorization and serializes binding.
        if let Err(error) = unsafe { session.context.bind(book, &session.application) } {
            unsafe { session.close(book) }?;
            return Err(errno(error));
        }
        Ok(session)
    }

    /// # Safety
    /// TA calls are serialized with closure. SCM remains available until cleanup finishes.
    pub(super) unsafe fn close(mut self, book: &mut SessionRegistry) -> Result {
        let revoked = book
            .fence(&self.application)
            .and_then(|()| self.context.close(book))
            .and_then(|()| book.revoke(&self.application));
        if let Err(error) = revoked {
            core::mem::forget(self.target);
            return Err(errno(error));
        }
        // SAFETY: Admission has been revoked, and the registry has confirmed call completion.
        let result = unsafe { self.target.close() };
        if let Err(error) = result {
            book.release_uncertain(&self.application).map_err(errno)?;
            return Err(error);
        }
        // SAFETY: TA shutdown, bridge removal, and memory release have been confirmed.
        unsafe { book.confirm_release(&self.application) }.map_err(errno)
    }
}
