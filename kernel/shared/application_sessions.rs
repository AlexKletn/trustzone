//! Accounting for open contexts on top of a single TA owner.
//!
//! The kernel adapter is required to serialize each operation with the registry and associate
//! the context with the open file. This model does not validate rights and does not cause TA.

use super::core::{self, ApplicationId, ApplicationKind, Binding, Call, Owner, OwnerKey, Stage};

#[path = "application_sessions/error.rs"]
mod error;
pub use error::Error;
#[path = "application_sessions/context.rs"]
mod context;
pub use context::Context;
#[path = "application_sessions/authorization.rs"]
mod authorization;
pub use authorization::Authorization;
#[path = "application_sessions/slot.rs"]
mod slot;
use slot::Slot;

/// Slots are limited at the compilation stage, no dynamic allocation is required.
pub struct Sessions<'a, const N: usize> {
    key: &'a OwnerKey,
    owner: Owner<'a>,
    binding: Option<Binding<'a>>,
    slots: [Option<Slot<'a>>; N],
    next_serial: u64,
}

impl<'a, const N: usize> Sessions<'a, N> {
    /// # Safety
    /// `place` indicates an exclusive memory for `Self`, which will remain valid until all
    /// references to the returned book are completed.
    #[allow(dead_code)]
    pub(crate) unsafe fn initialize_at(
        place: *mut ::core::mem::MaybeUninit<Self>,
        key: &'a OwnerKey,
    ) -> Result<(), Error> {
        let owner = Owner::new(key).map_err(Error::Owner)?;
        let target = place.cast::<Self>();
        unsafe {
            ::core::ptr::addr_of_mut!((*target).key).write(key);
            ::core::ptr::addr_of_mut!((*target).owner).write(owner);
            ::core::ptr::addr_of_mut!((*target).binding).write(None);
            let slots = ::core::ptr::addr_of_mut!((*target).slots).cast::<Option<Slot<'a>>>();
            for index in 0..N {
                slots.add(index).write(None);
            }
            ::core::ptr::addr_of_mut!((*target).next_serial).write(1);
        }
        Ok(())
    }

    pub(crate) fn next_serial(&self) -> u64 {
        self.next_serial
    }
    pub fn new(key: &'a OwnerKey) -> Result<Self, Error> {
        Ok(Self {
            key,
            owner: Owner::new(key).map_err(Error::Owner)?,
            binding: None,
            slots: [None; N],
            next_serial: 1,
        })
    }

    pub fn stage(&self) -> Stage {
        self.owner.stage()
    }

    /// Published only by an appendix already prepared by the adapter.
    pub fn publish(
        &mut self,
        kind: ApplicationKind,
        application: ApplicationId,
    ) -> Result<(), Error> {
        let binding = self
            .owner
            .publish(kind, application)
            .map_err(Error::Owner)?;
        self.binding = Some(binding);
        Ok(())
    }

    pub fn open(&mut self) -> Result<Context<'a>, Error> {
        if !matches!(self.owner.stage(), Stage::Unpublished | Stage::Available) {
            return Err(Error::Owner(core::Error::WrongStage {
                actual: self.owner.stage(),
            }));
        }
        let slot = self
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or(Error::Capacity)?;
        let serial = self.next_serial;
        let next = serial.checked_add(1).ok_or(Error::ContextExhausted)?;
        self.slots[slot] = Some(Slot {
            serial,
            binding: None,
            authorization_epoch: Some(0),
        });
        self.next_serial = next;
        Ok(Context {
            owner: self.key,
            slot,
            serial,
        })
    }

    fn contains(&self, context: &Context<'a>) -> bool {
        ::core::ptr::eq(self.key, context.owner)
            && matches!(self.slots.get(context.slot), Some(Some(slot)) if slot.serial == context.serial)
    }

    /// The current application for external authority verification, not permission.
    pub fn current_binding(&self) -> Option<Binding<'a>> {
        if self.owner.stage() == Stage::Available {
            self.binding
        } else {
            None
        }
    }

    /// Returns the binding of a specific file without allowing a new TA call.
    pub fn binding_for(&self, context: &Context<'a>) -> Result<Binding<'a>, Error> {
        if !self.contains(context) {
            return Err(Error::StaleContext);
        }
        let binding = self.slots[context.slot]
            .and_then(|slot| slot.binding)
            .ok_or(Error::StaleContext)?;
        if self.current_binding() != Some(binding) {
            return Err(Error::StaleAuthorization);
        }
        Ok(binding)
    }

    /// Fixes the adapter-verified resolution for a given context.
    ///
    /// # Safety
    /// The caller is obliged to verify the right of the open file that owns the `context` to
    /// access the `binding`; the file ID, opening and the `Binding` value itself do not
    /// replace such verification. Verification and permission creation should be protected
    /// from revocation of external authority and reuse of the file prior to consumption of the
    /// permission.
    pub unsafe fn authorize(
        &self,
        context: &Context<'a>,
        binding: Binding<'a>,
    ) -> Result<Authorization<'a>, Error> {
        if !self.contains(context) {
            return Err(Error::StaleContext);
        }
        let slot = self.slots[context.slot].ok_or(Error::StaleContext)?;
        if slot.binding.is_some() {
            return Err(Error::AlreadyBound);
        }
        let authorization_epoch = slot
            .authorization_epoch
            .ok_or(Error::AuthorizationExhausted)?;
        if self.current_binding() != Some(binding) {
            return Err(Error::StaleAuthorization);
        }
        Ok(Authorization {
            binding,
            slot: context.slot,
            serial: context.serial,
            authorization_epoch,
        })
    }

    /// Consumes permission only for the same context and generation.
    pub fn bind(
        &mut self,
        context: &Context<'a>,
        authorization: Authorization<'a>,
    ) -> Result<(), Error> {
        if !self.contains(context) {
            return Err(Error::StaleContext);
        }
        let slot = self.slots[context.slot].ok_or(Error::StaleContext)?;
        if slot.binding.is_some() {
            return Err(Error::AlreadyBound);
        }
        if authorization.slot != context.slot
            || authorization.serial != context.serial
            || Some(authorization.authorization_epoch) != slot.authorization_epoch
            || self.current_binding() != Some(authorization.binding)
        {
            return Err(Error::StaleAuthorization);
        }
        self.slots[context.slot]
            .as_mut()
            .ok_or(Error::StaleContext)?
            .binding = Some(authorization.binding);
        Ok(())
    }

    /// Revokes access to a single file and permissions not yet consumed. Prior challenges
    /// remain to be addressed until they are completed.
    pub fn revoke_context(&mut self, context: &Context<'a>) -> Result<(), Error> {
        if !self.contains(context) {
            return Err(Error::StaleContext);
        }
        let slot = self.slots[context.slot]
            .as_mut()
            .ok_or(Error::StaleContext)?;
        slot.binding = None;
        let Some(epoch) = slot.authorization_epoch else {
            return Err(Error::AuthorizationExhausted);
        };
        slot.authorization_epoch = epoch.checked_add(1);
        if slot.authorization_epoch.is_none() {
            return Err(Error::AuthorizationExhausted);
        }
        Ok(())
    }

    pub fn close(&mut self, context: Context<'a>) -> Result<(), (Error, Context<'a>)> {
        if !self.contains(&context) {
            return Err((Error::StaleContext, context));
        }
        self.slots[context.slot] = None;
        Ok(())
    }

    /// Each actual call must have a separate ticket before entering the TA.
    pub fn admit(&mut self, context: &Context<'a>) -> Result<Call<'a>, Error> {
        if !self.contains(context) {
            return Err(Error::StaleContext);
        }
        let binding = self.slots[context.slot]
            .and_then(|slot| slot.binding)
            .ok_or(Error::StaleContext)?;
        self.owner.admit(binding).map_err(Error::Owner)
    }

    /// # Safety
    /// The access of TA and other participants of this particular call to memory is complete.
    pub unsafe fn finish(&mut self, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        // SAFETY: The caller confirms the completion of access for this ticket.
        unsafe { self.owner.finish(call) }.map_err(|(error, call)| (Error::Owner(error), call))
    }

    pub(crate) fn check_finish(&self, call: &Call<'a>) -> Result<(), Error> {
        self.owner.check_finish(call).map_err(Error::Owner)
    }

    /// After the fencing, current calls end, new ones are not allowed.
    pub fn fence(&mut self) -> Result<(), Error> {
        self.owner.fence().map_err(Error::Owner)
    }

    /// Outdated open files lose the right to a new security authorization.
    pub fn revoke(&mut self) -> Result<(), Error> {
        self.owner.revoke().map_err(Error::Owner)?;
        self.slots.fill(None);
        Ok(())
    }

    /// Confirmation of release can only give a hardware adapter.
    /// # Safety
    /// All the conditions of ‘`Owner::confirm_release`’ for this generation have been met.
    pub unsafe fn confirm_release(&mut self) -> Result<(), Error> {
        // SAFETY: The conditions of release are confirmed by the calling adapter.
        unsafe { self.owner.confirm_release() }.map_err(Error::Owner)?;
        self.binding = None;
        Ok(())
    }

    /// Unknown cleaning closes the re-publication.
    pub fn release_uncertain(&mut self) -> Result<(), Error> {
        self.owner.release_uncertain().map_err(Error::Owner)?;
        self.binding = None;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn open_authorized_for_test(&mut self) -> Context<'a> {
        let mut context = self.open().unwrap();
        let binding = self.current_binding().unwrap();
        // SAFETY: Fake verification does not provide access to the device.
        let authorization = unsafe { self.authorize(&context, binding) }.unwrap();
        self.bind(&mut context, authorization).unwrap();
        context
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::num::NonZeroU32;

    fn app() -> ApplicationId {
        ApplicationId(NonZeroU32::new(7).unwrap())
    }
    fn finish<'a, const N: usize>(
        sessions: &mut Sessions<'a, N>,
        call: Call<'a>,
    ) -> Result<(), (Error, Call<'a>)> {
        // SAFETY: Fake calls do not use TA or hardware memory.
        unsafe { sessions.finish(call) }
    }
    fn confirm_release<const N: usize>(sessions: &mut Sessions<'_, N>) -> Result<(), Error> {
        // SAFETY: The fake book doesn't have any hardware resources.
        unsafe { sessions.confirm_release() }
    }

    #[test]
    fn unbound_open_has_no_authority_even_after_publication() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<1>::new(&key).unwrap();
        let context = sessions.open().unwrap();
        assert!(matches!(sessions.admit(&context), Err(Error::StaleContext)));
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        assert!(matches!(sessions.admit(&context), Err(Error::StaleContext)));
        sessions.close(context).unwrap();
        let mut bound = sessions.open().unwrap();
        assert!(matches!(sessions.admit(&bound), Err(Error::StaleContext)));
        let binding = sessions.current_binding().unwrap();
        // SAFETY: There is no real file or device in the test.
        let authorization = unsafe { sessions.authorize(&bound, binding) }.unwrap();
        sessions.bind(&mut bound, authorization).unwrap();
        assert!(sessions.admit(&bound).is_ok());
    }

    #[test]
    fn authorization_is_scoped_to_context_and_cannot_rebind() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<2>::new(&key).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let first = sessions.open().unwrap();
        let mut second = sessions.open().unwrap();
        let binding = sessions.current_binding().unwrap();
        // SAFETY: The front adapter checks the resolution of the first context.
        let foreign = unsafe { sessions.authorize(&first, binding) }.unwrap();
        assert_eq!(
            sessions.bind(&mut second, foreign),
            Err(Error::StaleAuthorization)
        );
        assert!(matches!(sessions.admit(&second), Err(Error::StaleContext)));
        // SAFETY: Both permissions relate to the same verified context.
        let first_auth = unsafe { sessions.authorize(&first, binding) }.unwrap();
        let repeated = unsafe { sessions.authorize(&first, binding) }.unwrap();
        // The context is shared by an open file; only the registry changes.
        sessions.bind(&first, first_auth).unwrap();
        assert_eq!(sessions.bind(&first, repeated), Err(Error::AlreadyBound));
    }

    #[test]
    fn stale_authorization_cannot_bind_after_revoke_and_slot_reuse() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<1>::new(&key).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let context = sessions.open().unwrap();
        let binding = sessions.current_binding().unwrap();
        // SAFETY: Permission is granted by the front owner for this file.
        let old = unsafe { sessions.authorize(&context, binding) }.unwrap();
        sessions.fence().unwrap();
        sessions.revoke().unwrap();
        confirm_release(&mut sessions).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let mut replacement = sessions.open().unwrap();
        assert_eq!(
            sessions.bind(&mut replacement, old),
            Err(Error::StaleAuthorization)
        );
        assert!(matches!(
            sessions.admit(&replacement),
            Err(Error::StaleContext)
        ));
        // SAFETY: In the test, the older generation was tested.
        assert_eq!(
            unsafe { sessions.authorize(&replacement, binding) }.unwrap_err(),
            Error::StaleAuthorization
        );
    }

    #[test]
    fn foreign_owner_and_binding_are_refused() {
        let first_key = OwnerKey::new();
        let second_key = OwnerKey::new();
        let mut first = Sessions::<1>::new(&first_key).unwrap();
        let mut second = Sessions::<1>::new(&second_key).unwrap();
        first
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        second
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let first_context = first.open().unwrap();
        let mut second_context = second.open().unwrap();
        let first_binding = first.current_binding().unwrap();
        // SAFETY: Fake owners do not allow real transactions.
        assert_eq!(
            unsafe { second.authorize(&first_context, first_binding) }.unwrap_err(),
            Error::StaleContext
        );
        // SAFETY: In the test, someone else's binding is intentionally transferred.
        assert_eq!(
            unsafe { second.authorize(&second_context, first_binding) }.unwrap_err(),
            Error::StaleAuthorization
        );
        // SAFETY: False permission is given to the first context.
        let authorization = unsafe { first.authorize(&first_context, first_binding) }.unwrap();
        assert_eq!(
            second.bind(&mut second_context, authorization),
            Err(Error::StaleAuthorization)
        );
    }

    #[test]
    fn context_revocation_invalidates_issued_authorizations_without_affecting_other_file() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<2>::new(&key).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let mut first = sessions.open().unwrap();
        let second = sessions.open_authorized_for_test();
        let binding = sessions.current_binding().unwrap();
        // SAFETY: The fake adapter checked the powers of the first file.
        let initial = unsafe { sessions.authorize(&first, binding) }.unwrap();
        // SAFETY: Delayed permission refers to the same file.
        let stale = unsafe { sessions.authorize(&first, binding) }.unwrap();
        sessions.bind(&mut first, initial).unwrap();
        let active = sessions.admit(&first).unwrap();
        sessions.revoke_context(&first).unwrap();
        assert!(matches!(sessions.admit(&first), Err(Error::StaleContext)));
        assert_eq!(
            sessions.bind(&mut first, stale),
            Err(Error::StaleAuthorization)
        );
        let other = sessions.admit(&second).unwrap();
        finish(&mut sessions, other).unwrap();
        // SAFETY: After the revocation, the authority of the file is checked again.
        let fresh = unsafe { sessions.authorize(&first, binding) }.unwrap();
        sessions.bind(&mut first, fresh).unwrap();
        let new_call = sessions.admit(&first).unwrap();
        finish(&mut sessions, new_call).unwrap();
        sessions.fence().unwrap();
        assert_eq!(
            sessions.revoke(),
            Err(Error::Owner(core::Error::CallsInFlight))
        );
        finish(&mut sessions, active).unwrap();
        sessions.revoke().unwrap();
        confirm_release(&mut sessions).unwrap();
    }

    #[test]
    fn repeated_revocation_and_foreign_context_cannot_revive_old_authorization() {
        let first_key = OwnerKey::new();
        let second_key = OwnerKey::new();
        let mut first = Sessions::<1>::new(&first_key).unwrap();
        let mut second = Sessions::<1>::new(&second_key).unwrap();
        first
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        second
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let mut context = first.open().unwrap();
        let binding = first.current_binding().unwrap();
        // SAFETY: There is no real file or device in the test.
        let stale = unsafe { first.authorize(&context, binding) }.unwrap();
        assert_eq!(second.revoke_context(&context), Err(Error::StaleContext));
        first.revoke_context(&context).unwrap();
        first.revoke_context(&context).unwrap();
        assert_eq!(
            first.bind(&mut context, stale),
            Err(Error::StaleAuthorization)
        );
        first.close(context).unwrap();
    }

    #[test]
    fn authorization_epoch_exhaustion_closes_context_without_wrapping() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<1>::new(&key).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let mut context = sessions.open().unwrap();
        let binding = sessions.current_binding().unwrap();
        sessions.slots[context.slot]
            .as_mut()
            .unwrap()
            .authorization_epoch = Some(u64::MAX);
        // SAFETY: There is no real file or device in the test.
        let stale = unsafe { sessions.authorize(&context, binding) }.unwrap();
        assert_eq!(
            sessions.revoke_context(&context),
            Err(Error::AuthorizationExhausted)
        );
        assert_eq!(
            sessions.bind(&mut context, stale),
            Err(Error::StaleAuthorization)
        );
        // SAFETY: Check the failure of the exhausted counter.
        assert_eq!(
            unsafe { sessions.authorize(&context, binding) }.unwrap_err(),
            Error::AuthorizationExhausted
        );
        assert!(matches!(sessions.admit(&context), Err(Error::StaleContext)));
        sessions.close(context).unwrap();
    }

    #[test]
    fn unpublished_contexts_are_capacity_limited_and_owned() {
        let first_key = OwnerKey::new();
        let second_key = OwnerKey::new();
        let mut first = Sessions::<1>::new(&first_key).unwrap();
        let mut second = Sessions::<1>::new(&second_key).unwrap();
        let context = first.open().unwrap();
        assert!(matches!(first.open(), Err(Error::Capacity)));
        let (_, context) = second.close(context).unwrap_err();
        first.close(context).unwrap();
        assert!(first.open().is_ok());
    }

    #[test]
    fn fencing_all_contexts_waits_for_every_admitted_call() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<2>::new(&key).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let first = sessions.open_authorized_for_test();
        let second = sessions.open_authorized_for_test();
        let call = sessions.admit(&first).unwrap();
        sessions.fence().unwrap();
        assert!(matches!(
            sessions.admit(&second),
            Err(Error::Owner(core::Error::WrongStage {
                actual: Stage::Closing
            }))
        ));
        assert_eq!(
            sessions.revoke(),
            Err(Error::Owner(core::Error::CallsInFlight))
        );
        finish(&mut sessions, call).unwrap();
        sessions.revoke().unwrap();
        assert!(matches!(sessions.admit(&first), Err(Error::StaleContext)));
        assert!(sessions.close(second).is_err());
    }

    #[test]
    fn reused_slot_and_application_do_not_revive_old_context() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<1>::new(&key).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let old = sessions.open_authorized_for_test();
        sessions.fence().unwrap();
        sessions.revoke().unwrap();
        confirm_release(&mut sessions).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let current = sessions.open_authorized_for_test();
        assert!(matches!(sessions.admit(&old), Err(Error::StaleContext)));
        let call = sessions.admit(&current).unwrap();
        finish(&mut sessions, call).unwrap();
    }

    #[test]
    fn foreign_context_and_call_are_returned_to_their_owner() {
        let first_key = OwnerKey::new();
        let second_key = OwnerKey::new();
        let mut first = Sessions::<1>::new(&first_key).unwrap();
        let mut second = Sessions::<1>::new(&second_key).unwrap();
        first
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        second
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let context = first.open_authorized_for_test();
        let call = first.admit(&context).unwrap();
        let (_, context) = second.close(context).unwrap_err();
        let (_, call) = finish(&mut second, call).unwrap_err();
        finish(&mut first, call).unwrap();
        first.close(context).unwrap();
    }

    #[test]
    fn capacity_and_serial_exhaustion_do_not_allocate_slots() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<1>::new(&key).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let context = sessions.open().unwrap();
        assert!(matches!(sessions.open(), Err(Error::Capacity)));
        sessions.close(context).unwrap();
        sessions.next_serial = u64::MAX;
        assert!(matches!(sessions.open(), Err(Error::ContextExhausted)));
        assert_eq!(sessions.slots, [None]);
    }

    #[test]
    fn closing_context_does_not_finish_in_flight_call() {
        let key = OwnerKey::new();
        let mut sessions = Sessions::<1>::new(&key).unwrap();
        sessions
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let context = sessions.open_authorized_for_test();
        let call = sessions.admit(&context).unwrap();
        sessions.close(context).unwrap();
        sessions.fence().unwrap();
        assert_eq!(
            sessions.revoke(),
            Err(Error::Owner(core::Error::CallsInFlight))
        );
        finish(&mut sessions, call).unwrap();
        sessions.revoke().unwrap();
        sessions.release_uncertain().unwrap();
        assert!(matches!(
            sessions.publish(ApplicationKind::named("example-ta"), app()),
            Err(Error::Owner(core::Error::WrongStage {
                actual: Stage::ReleaseUncertain
            }))
        ));
    }
}
