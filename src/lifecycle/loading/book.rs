use core::mem::ManuallyDrop;
use crate::{core::{ApplicationId, ApplicationKind}, dispatch::RetainedBuffers, lifecycle::{ModuleLease, Registry}};
use super::{LoadError, LoadKey, LoadReleased, LoadResident, LoadSlot, LoadStage, LoadSubmitted, LoadTicket, LoadUnknown};

pub(crate) struct LoadBook<'a, const CAPACITY: usize> {
    key: &'a LoadKey,
    slots: [Option<LoadSlot>; CAPACITY],
    next_serial: u64,
}

impl<'a, const CAPACITY: usize> LoadBook<'a, CAPACITY> {
    /// # Safety
    /// A single registry covers all overlapping TA resources and identities. Its key and the
    /// registry itself remain alive until TZ access has provably ended.
    pub(crate) unsafe fn claim(key: &'a LoadKey) -> Result<Self, LoadError> {
        if !key.claim() { return Err(LoadError::AlreadyClaimed); }
        Ok(Self { key, slots: [None; CAPACITY], next_serial: 1 })
    }

    pub(crate) fn begin<B: RetainedBuffers, P: ModuleLease>(&mut self, kind: ApplicationKind, image: B, pin: P) -> Result<LoadTicket<'a, B, P>, (LoadError, B, P)> {
        if self.slots.iter().flatten().any(|slot| slot.kind == kind) {
            return Err((LoadError::Duplicate, image, pin));
        }
        let Some(index) = self.slots.iter().position(Option::is_none) else {
            return Err((LoadError::Capacity, image, pin));
        };
        let Some(next) = self.next_serial.checked_add(1) else {
            return Err((LoadError::Exhausted, image, pin));
        };
        let serial = self.next_serial;
        self.next_serial = next;
        self.slots[index] = Some(LoadSlot { kind, serial, stage: LoadStage::Reserved });
        Ok(LoadTicket { key: self.key, index, serial, image: ManuallyDrop::new(image), pin: ManuallyDrop::new(pin) })
    }

    fn slot<B: RetainedBuffers, P: ModuleLease>(&mut self, ticket: &LoadTicket<'a, B, P>) -> Result<&mut LoadSlot, LoadError> {
        if !core::ptr::eq(self.key, ticket.key) { return Err(LoadError::Foreign); }
        let slot = self.slots.get_mut(ticket.index).and_then(Option::as_mut).ok_or(LoadError::Stale)?;
        if slot.serial != ticket.serial { return Err(LoadError::Stale); }
        Ok(slot)
    }

    pub(crate) fn submit<B: RetainedBuffers, P: ModuleLease>(&mut self, ticket: LoadTicket<'a, B, P>) -> Result<LoadSubmitted<'a, B, P>, (LoadError, LoadTicket<'a, B, P>)> {
        match self.slot(&ticket) {
            Ok(slot) if slot.stage == LoadStage::Reserved => slot.stage = LoadStage::Submitted,
            Ok(_) => return Err((LoadError::WrongStage, ticket)),
            Err(error) => return Err((error, ticket)),
        }
        Ok(LoadSubmitted(ticket))
    }

    /// # Safety
    /// Trusted environment and other devices do not receive image addresses and do not access
    /// it; resource deletion is allowed under the owner's contract.
    pub(crate) unsafe fn abort_unsubmitted<B: RetainedBuffers, P: ModuleLease>(&mut self, ticket: LoadTicket<'a, B, P>) -> Result<LoadReleased<'_, 'a, B, P, CAPACITY>, (LoadError, LoadTicket<'a, B, P>)> {
        match self.slot(&ticket) {
            Ok(slot) if slot.stage == LoadStage::Reserved => {}
            Ok(_) => return Err((LoadError::WrongStage, ticket)),
            Err(error) => return Err((error, ticket)),
        }
        Ok(LoadReleased::new(self, ticket))
    }

    pub(crate) fn unknown<B: RetainedBuffers, P: ModuleLease>(&mut self, submitted: LoadSubmitted<'a, B, P>) -> Result<LoadUnknown<'a, B, P>, (LoadError, LoadSubmitted<'a, B, P>)> {
        let ticket = &submitted.0;
        match self.slot(&ticket) {
            Ok(slot) if slot.stage == LoadStage::Submitted => slot.stage = LoadStage::Unknown,
            Ok(_) => return Err((LoadError::WrongStage, submitted)),
            Err(error) => return Err((error, submitted)),
        }
        Ok(LoadUnknown { _ticket: submitted.0 })
    }

    /// # Safety
    /// The adapter has confirmed the refusal prior to any provision of the image to TZ or
    /// devices; no one may continue to address it.
    pub(crate) unsafe fn abort_not_dispatched<B: RetainedBuffers, P: ModuleLease>(&mut self, submitted: LoadSubmitted<'a, B, P>) -> Result<LoadReleased<'_, 'a, B, P, CAPACITY>, (LoadError, LoadSubmitted<'a, B, P>)> {
        match self.slot(&submitted.0) {
            Ok(slot) if slot.stage == LoadStage::Submitted => {}
            Ok(_) => return Err((LoadError::WrongStage, submitted)),
            Err(error) => return Err((error, submitted)),
        }
        let ticket = submitted.0;
        Ok(LoadReleased::new(self, ticket))
    }

    /// # Safety
    /// The download of this image and ID is confirmed by a trusted environment; the registry
    /// and registry are serialized with other downloads and reviews.
    pub(crate) unsafe fn complete<B: RetainedBuffers, P: ModuleLease, const APPLICATIONS: usize, const CONTEXTS: usize>(&mut self, registry: &mut Registry<'a, APPLICATIONS, CONTEXTS>, submitted: LoadSubmitted<'a, B, P>, id: ApplicationId) -> Result<LoadResident<'a, B, P>, (LoadError, LoadUnknown<'a, B, P>)> {
        let ticket = submitted.0;
        let slot = match self.slot(&ticket) {
            Ok(slot) if slot.stage == LoadStage::Submitted => slot,
            Ok(_) => return Err((LoadError::WrongStage, LoadUnknown { _ticket: ticket })),
            Err(error) => return Err((error, LoadUnknown { _ticket: ticket })),
        };
        match unsafe { registry.publish(slot.kind, id) } {
            Ok(application) => {
                slot.stage = LoadStage::Resident;
                Ok(LoadResident { application, ticket })
            }
            Err(error) => {
                slot.stage = LoadStage::Unknown;
                Err((LoadError::Publication(error), LoadUnknown { _ticket: ticket }))
            }
        }
    }

    /// # Safety
    /// TA, listeners and DMA have terminated and will not resume access to image and all
    /// related resources; the recall of bridges and readiness to clean up have been confirmed.
    pub(crate) unsafe fn release<B: RetainedBuffers, P: ModuleLease, const APPLICATIONS: usize, const CONTEXTS: usize>(&mut self, registry: &mut Registry<'a, APPLICATIONS, CONTEXTS>, resident: LoadResident<'a, B, P>) -> Result<LoadReleased<'_, 'a, B, P, CAPACITY>, (LoadError, LoadResident<'a, B, P>)> {
        match self.slot(&resident.ticket) {
            Ok(slot) if slot.stage == LoadStage::Resident => {}
            Ok(_) => return Err((LoadError::WrongStage, resident)),
            Err(error) => return Err((error, resident)),
        }
        if let Err(error) = unsafe { registry.confirm_release(&resident.application) } {
            return Err((LoadError::Publication(error), resident));
        }
        Ok(LoadReleased::new(self, resident.ticket))
    }

    pub(super) fn finish_cleanup(&mut self, index: usize, serial: u64) {
        let slot = self.slots.get_mut(index).expect("слот загрузки существует");
        assert!(slot.is_some_and(|slot| slot.serial == serial));
        *slot = None;
    }
}
