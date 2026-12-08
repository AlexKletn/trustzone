use super::{CreateError, DeletionError, RegistrationError, ResourceHold, ResourceKey, ResourceOwner};

#[must_use]
pub(crate) struct HeldResource<R: ResourceHold> {
    owner: ResourceOwner<'static>,
    resource: Option<R>,
}

impl<R: ResourceHold> HeldResource<R> {
    /// # Safety
    /// The key is unique across all overlapping physical ranges and bridges. The factory never
    /// exposes the resource to TZ and cleans up incomplete allocations on failure. The caller
    /// serializes DMA access.
    pub(crate) unsafe fn claim<E>(key: &'static ResourceKey, prepare: impl FnOnce() -> Result<R, E>) -> Result<Self, CreateError<E>> {
        let mut owner = unsafe { ResourceOwner::claim(key) }.map_err(CreateError::Ownership)?;
        let resource = match prepare() {
            Ok(resource) => resource,
            Err(error) => {
                // SAFETY: On error, the factory cleans up the unpublished allocation.
                unsafe { owner.abort_unexposed() }.map_err(CreateError::Ownership)?;
                return Err(CreateError::Prepare(error));
            }
        };
        Ok(Self { owner, resource: Some(resource) })
    }

    pub(crate) fn owner(&mut self) -> &mut ResourceOwner<'static> {
        &mut self.owner
    }

    /// # Safety
    /// The resource satisfies ResourceHold for the entire bridge range. Return Ok only after
    /// registration of this exact range has been confirmed. The owner serializes CPU access
    /// and detach.
    pub(crate) unsafe fn register_bridge<H, E>(
        &mut self,
        submit: impl FnOnce(&R) -> Result<H, E>,
    ) -> Result<H, RegistrationError<E>> {
        self.owner.begin_registration().map_err(RegistrationError::Ownership)?;
        match submit(unsafe { self.resource() }) {
            Ok(handle) => {
                unsafe { self.owner.registration_confirmed() }.map_err(RegistrationError::Ownership)?;
                Ok(handle)
            }
            Err(error) => {
                self.owner.mark_uncertain().map_err(RegistrationError::Ownership)?;
                Err(RegistrationError::Unknown(error))
            }
        }
    }

    /// # Safety
    /// The caller has confirmed that the TA and all other bridge users have stopped. A
    /// successful callback confirms bridge removal and release of associated DMA mappings. The
    /// callback retains resources if the outcome is unknown.
    pub(crate) unsafe fn delete_bridge<E>(
        &mut self,
        withdraw: impl FnOnce(&mut R) -> Result<(), E>,
    ) -> Result<(), DeletionError<E>> {
        unsafe { self.owner.begin_deletion() }.map_err(DeletionError::Ownership)?;
        let resource = self.resource.as_mut().expect("resource is held until release");
        match withdraw(resource) {
            Ok(()) => unsafe { self.owner.deletion_confirmed() }.map_err(DeletionError::Ownership),
            Err(error) => {
                self.owner.mark_uncertain().map_err(DeletionError::Ownership)?;
                Err(DeletionError::Unknown(error))
            }
        }
    }

    /// # Safety
    /// The caller preserves synchronization and CPU/TA aliasing requirements.
    pub(crate) unsafe fn resource(&self) -> &R {
        self.resource.as_ref().expect("ресурс принадлежит владельцу")
    }

    pub(crate) fn try_release(self) -> Result<(), Self> {
        if !self.owner.may_unbind() { return Err(self); }
        Ok(())
    }
}

impl<R: ResourceHold> Drop for HeldResource<R> {
    fn drop(&mut self) {
        if self.owner.may_unbind() {
            drop(self.resource.take());
        } else if let Some(resource) = self.resource.take() {
            core::mem::forget(resource);
        }
    }
}
