use super::{Error, ResourceKey, Stage};
#[cfg(test)]
use super::Call;

pub(crate) struct ResourceOwner<'a> {
    key: &'a ResourceKey,
    stage: Stage,
    calls: usize,
}

impl Drop for ResourceOwner<'_> {
    fn drop(&mut self) {
        if self.may_unbind() {
            self.key.release();
        }
    }
}

impl<'a> ResourceOwner<'a> {
    /// # Safety
    /// The key is the only one for physically intersecting resources and is retained until
    /// they are released.
    pub(crate) unsafe fn claim(key: &'a ResourceKey) -> Result<Self, Error> {
        if !key.claim() { return Err(Error::AlreadyClaimed); }
        Ok(Self { key, stage: Stage::Prepared, calls: 0 })
    }

    #[cfg(test)]
    pub(crate) fn stage(&self) -> Stage { self.stage }

    pub(crate) fn may_unbind(&self) -> bool { self.stage == Stage::Released }

    /// # Safety
    /// The bridge was not created, the DMA maps and resources were released.
    pub(crate) unsafe fn abort_unexposed(&mut self) -> Result<(), Error> {
        self.transition(Stage::Prepared, Stage::Released)
    }

    pub(crate) fn begin_registration(&mut self) -> Result<(), Error> {
        self.transition(Stage::Prepared, Stage::Registering)
    }

    /// # Safety
    /// Successful registration of this particular bridge is confirmed; memory and DMA are
    /// retained.
    pub(crate) unsafe fn registration_confirmed(&mut self) -> Result<(), Error> {
        self.transition(Stage::Registering, Stage::Bridged)
    }

    #[cfg(test)]
    pub(crate) fn admit(&mut self) -> Result<Call<'a>, Error> {
        if self.stage != Stage::Bridged { return Err(Error::WrongStage); }
        self.calls = self.calls.checked_add(1).ok_or(Error::CounterExhausted)?;
        Ok(Call(self.key))
    }

    /// # Safety
    /// This call and all of its accesses to memory have completed.
    #[cfg(test)]
    pub(crate) unsafe fn finish(&mut self, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        if !core::ptr::eq(self.key, call.0) { return Err((Error::ForeignCall, call)); }
        if !matches!(self.stage, Stage::Bridged | Stage::Draining | Stage::Fenced) || self.calls == 0 {
            return Err((Error::WrongStage, call));
        }
        self.calls -= 1;
        Ok(())
    }

    pub(crate) fn begin_drain(&mut self) -> Result<(), Error> {
        self.transition(Stage::Bridged, Stage::Draining)
    }

    /// # Safety
    /// New calls from TA, listeners and DMA have been closed and stopped; no access is
    /// available outside of accounted calls.
    pub(crate) unsafe fn begin_deletion(&mut self) -> Result<(), Error> {
        if self.stage != Stage::Draining { return Err(Error::WrongStage); }
        if self.calls != 0 { return Err(Error::CallsInFlight); }
        self.stage = Stage::Deleting;
        Ok(())
    }

    /// # Safety
    /// Bridge removal, the end of accesses, and DMA cleanup are confirmed independently.
    pub(crate) unsafe fn deletion_confirmed(&mut self) -> Result<(), Error> {
        self.transition(Stage::Deleting, Stage::Released)
    }

    pub(crate) fn mark_uncertain(&mut self) -> Result<(), Error> {
        if !matches!(self.stage, Stage::Registering | Stage::Bridged | Stage::Draining | Stage::Deleting) {
            return Err(Error::WrongStage);
        }
        self.stage = Stage::Fenced;
        Ok(())
    }

    fn transition(&mut self, expected: Stage, next: Stage) -> Result<(), Error> {
        if self.stage != expected { return Err(Error::WrongStage); }
        self.stage = next;
        Ok(())
    }
}
