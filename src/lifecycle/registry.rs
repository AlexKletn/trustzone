#[cfg(test)]
use core::mem::ManuallyDrop;
use super::{Application, Call, Error, Session, Slot};
#[cfg(test)]
use super::Unknown;
use super::allocation::{allocate_slot, SlotBox};
#[path = "pinned_registry.rs"]
mod pinned_registry;
use crate::core::{ApplicationId, ApplicationKind, OwnerKey, Stage};
#[cfg(test)]
use crate::dispatch::RetainedBuffers;

pub(crate) struct Registry<'a, const APPLICATIONS: usize, const CONTEXTS: usize> {
    keys: &'a [OwnerKey; APPLICATIONS],
    slots: [Option<SlotBox<'a, CONTEXTS>>; APPLICATIONS],
}

impl<'a, const APPLICATIONS: usize, const CONTEXTS: usize> Registry<'a, APPLICATIONS, CONTEXTS> {
    pub(crate) const fn new(keys: &'a [OwnerKey; APPLICATIONS]) -> Self {
        Self { keys, slots: [const { None }; APPLICATIONS] }
    }

    /// # Safety
    /// Downloading and possession of the resources of this application are confirmed by the
    /// caller; publication is not a substitute for verification of authority or exclusivity of
    /// resources.
    pub(crate) unsafe fn publish(&mut self, kind: ApplicationKind, id: ApplicationId) -> Result<Application<'a>, Error> {
        if self.slots.iter().flatten().filter_map(|slot| slot.identity)
            .any(|(existing_kind, existing_id)| existing_kind == kind || existing_id == id) {
            return Err(Error::DuplicateApplication);
        }
        let index = self.slots.iter().position(|slot| slot.as_ref().is_none_or(|slot| slot.identity.is_none()))
            .ok_or(Error::Capacity)?;
        let slot = &mut self.slots[index];
        if slot.is_none() {
            *slot = Some(allocate_slot(&self.keys[index])?);
        }
        let slot = slot.as_mut().ok_or(Error::Capacity)?;
        let generation = slot.generation.checked_add(1).ok_or(Error::GenerationExhausted)?;
        slot.sessions.publish(kind, id).map_err(Error::Session)?;
        slot.identity = Some((kind, id));
        slot.generation = generation;
        Ok(Application { owner: &self.keys[index], index, generation })
    }

    fn slot(&mut self, app: &Application<'a>) -> Result<&mut Slot<'a, CONTEXTS>, Error> {
        let key = self.keys.get(app.index).ok_or(Error::ForeignApplication)?;
        if !core::ptr::eq(key, app.owner) { return Err(Error::ForeignApplication); }
        let slot = self.slots.get_mut(app.index).and_then(Option::as_mut).ok_or(Error::StaleApplication)?;
        if slot.generation != app.generation || slot.identity.is_none() { return Err(Error::StaleApplication); }
        Ok(&mut **slot)
    }

    pub(crate) fn open(&mut self, app: &Application<'a>) -> Result<Session<'a>, Error> {
        let context = self.slot(app)?.sessions.open().map_err(Error::Session)?;
        Ok(Session { application: Application { owner: app.owner, index: app.index, generation: app.generation }, context })
    }

    /// # Safety
    /// The caller has verified the authority of this open file to this TA and serializes the
    /// check with the revocation of authority and the closure of the file.
    pub(crate) unsafe fn authorize(&mut self, session: &Session<'a>) -> Result<(), Error> {
        let sessions = &mut self.slot(&session.application)?.sessions;
        let binding = sessions.current_binding().ok_or(Error::StaleApplication)?;
        let authorization = unsafe { sessions.authorize(&session.context, binding) }.map_err(Error::Session)?;
        sessions.bind(&session.context, authorization).map_err(Error::Session)
    }

    fn admit_raw(&mut self, session: &Session<'a>) -> Result<Call<'a>, Error> {
        let ticket = self.slot(&session.application)?.sessions.admit(&session.context).map_err(Error::Session)?;
        Ok(Call { application: Application { owner: session.application.owner, index: session.application.index, generation: session.application.generation }, ticket })
    }

    /// # Safety
    /// All TA accesses to the resources of this call have been confirmed complete.
    unsafe fn finish_raw(&mut self, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        let slot = match self.slot(&call.application) { Ok(slot) => slot, Err(error) => return Err((error, call)) };
        unsafe { slot.sessions.finish(call.ticket) }.map_err(|(error, ticket)| (Error::Session(error), Call { application: call.application, ticket }))
    }

    /// # Safety
    /// The call belongs to this registry. Its resources include all allocations, bridges,
    /// and mappings available to the TA. Leaking them preserves them until the TA stops.
    /// If a physical region is shared, the caller also fences the other owners. The registry
    /// and its keys stay alive, pinned, and in sole ownership of the hardware resources until
    /// access has demonstrably stopped. The caller holds a module reference for that entire
    /// period. `Unknown` does not pin the module itself.
    #[cfg(test)]
    pub(crate) unsafe fn unknown<B: RetainedBuffers>(&mut self, call: Call<'a>, resources: B) -> Unknown<'a, B> {
        let error = match self.slot(&call.application) {
            Ok(slot) if slot.sessions.stage() == Stage::Closing => None,
            Ok(slot) => slot.sessions.fence().map_err(Error::Session).err(),
            Err(error) => Some(error),
        };
        Unknown { _call: ManuallyDrop::new(call), _resources: ManuallyDrop::new(resources), fence_error: error }
    }

    #[cfg(test)]
    pub(crate) fn admit(&mut self, session: &Session<'a>) -> Result<Call<'a>, Error> {
        self.admit_raw(session)
    }

    #[cfg(test)]
    pub(crate) unsafe fn finish(&mut self, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        unsafe { self.finish_raw(call) }
    }

    pub(crate) fn fence(&mut self, app: &Application<'a>) -> Result<(), Error> {
        self.slot(app)?.sessions.fence().map_err(Error::Session)
    }

    pub(crate) fn revoke(&mut self, app: &Application<'a>) -> Result<(), Error> {
        self.slot(app)?.sessions.revoke().map_err(Error::Session)
    }

    /// # Safety
    /// TA and the rest of the members no longer have access to generational resources.
    pub(crate) unsafe fn confirm_release(&mut self, app: &Application<'a>) -> Result<(), Error> {
        let slot = self.slot(app)?;
        unsafe { slot.sessions.confirm_release() }.map_err(Error::Session)?;
        slot.identity = None;
        Ok(())
    }

    pub(crate) fn release_uncertain(&mut self, app: &Application<'a>) -> Result<(), Error> {
        self.slot(app)?.sessions.release_uncertain().map_err(Error::Session)
    }

    pub(crate) fn close(&mut self, session: Session<'a>) -> Result<(), (Error, Session<'a>)> {
        let app = &session.application;
        let Some(key) = self.keys.get(app.index) else { return Err((Error::ForeignApplication, session)); };
        if !core::ptr::eq(key, app.owner) { return Err((Error::ForeignApplication, session)); }
        let Some(slot) = self.slots.get(app.index).and_then(Option::as_ref) else {
            return Err((Error::StaleApplication, session));
        };
        if slot.generation > app.generation
            || (slot.generation == app.generation
                && matches!(slot.sessions.stage(), Stage::Revoked | Stage::ReleaseUncertain | Stage::Unpublished))
        {
            return Ok(());
        }
        let slot = match self.slot(&session.application) { Ok(slot) => slot, Err(error) => return Err((error, session)) };
        slot.sessions.close(session.context).map_err(|(error, context)| (Error::Session(error), Session { application: session.application, context }))
    }
}
