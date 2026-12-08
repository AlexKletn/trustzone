use core::mem::ManuallyDrop;
use super::Registry;
use super::super::{Error, ModuleLease, PinnedCall, PinnedUnknown, Session};
use crate::{core::Stage, dispatch::RetainedBuffers};

impl<'a, const APPLICATIONS: usize, const CONTEXTS: usize> Registry<'a, APPLICATIONS, CONTEXTS> {
    pub(crate) fn fence_pinned<P: ModuleLease>(&mut self, pinned: &PinnedCall<'a, P>) -> Result<(), Error> {
        let slot = self.slot(&pinned.call.application)?;
        if slot.sessions.stage() == Stage::Closing { return Ok(()); }
        slot.sessions.fence().map_err(Error::Session)
    }

    pub(crate) fn admit_pinned<P: ModuleLease>(&mut self, session: &Session<'a>, pin: P) -> Result<PinnedCall<'a, P>, Error> {
        let call = self.admit_raw(session)?;
        Ok(PinnedCall { call: ManuallyDrop::new(call), pin: ManuallyDrop::new(pin) })
    }

    /// # Safety
    /// All TA and device calls on this ticket have been completed and will no longer be
    /// renewed; buffers and bridges are held until this confirmation.
    pub(crate) unsafe fn finish_pinned<P: ModuleLease>(&mut self, pinned: PinnedCall<'a, P>) -> Result<(), (Error, PinnedCall<'a, P>)> {
        let PinnedCall { call, pin } = pinned;
        let call = ManuallyDrop::into_inner(call);
        match unsafe { self.finish_raw(call) } {
            Ok(()) => {
                drop(ManuallyDrop::into_inner(pin));
                Ok(())
            }
            Err((error, call)) => Err((error, PinnedCall { call: ManuallyDrop::new(call), pin })),
        }
    }

    /// # Safety
    /// Resources include all areas and displays of the call and are stored in the event of a
    /// leak; the total physical resource is further guarded by its owner.
    pub(crate) unsafe fn unknown_pinned<B: RetainedBuffers, P: ModuleLease>(&mut self, pinned: PinnedCall<'a, P>, resources: B) -> PinnedUnknown<'a, B, P> {
        let resources = ManuallyDrop::new(resources);
        let error = self.fence_pinned(&pinned).err();
        PinnedUnknown { _call: pinned, _resources: resources, fence_error: error }
    }
}
