//! Portable accounting of admission to a trusted application.
//!
//! The adapter must serialize operations on the owner. The key belongs to one owner for
//! the entire duration of its existence, and its address remains occupied as long as the
//! bindings and tickets are alive. The model does not call TZ and does not itself confirm the
//! release of memory or stop the application.

use core::num::NonZeroU64;
use core::sync::atomic::Ordering;
#[path = "application_kind.rs"]
mod application_kind;
pub use application_kind::ApplicationKind;

#[path = "application_owner/owner_key.rs"]
mod owner_key;
pub use owner_key::OwnerKey;
#[path = "application_owner/application_id.rs"]
mod application_id;
pub use application_id::ApplicationId;
#[path = "application_owner/binding.rs"]
mod binding;
pub use binding::Binding;
#[path = "application_owner/stage.rs"]
mod stage;
pub use stage::Stage;
#[path = "application_owner/error.rs"]
mod error;
pub use error::Error;
#[path = "application_owner/call.rs"]
mod call;
pub use call::Call;

pub struct Owner<'a> {
    key: &'a OwnerKey,
    stage: Stage,
    generation: u64,
    binding: Option<Binding<'a>>,
    in_flight: u32,
}

impl<'a> Owner<'a> {
    pub fn new(key: &'a OwnerKey) -> Result<Self, Error> {
        if key
            .claimed
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(Error::OwnerAlreadyClaimed);
        }
        Ok(Self {
            key,
            stage: Stage::Unpublished,
            generation: 0,
            binding: None,
            in_flight: 0,
        })
    }

    pub const fn stage(&self) -> Stage {
        self.stage
    }

    pub const fn in_flight(&self) -> u32 {
        self.in_flight
    }

    /// Call only after the preparation of mandatory resources by the adapter.
    pub fn publish(
        &mut self,
        kind: ApplicationKind,
        application: ApplicationId,
    ) -> Result<Binding<'a>, Error> {
        if self.stage != Stage::Unpublished {
            return Err(Error::WrongStage { actual: self.stage });
        }
        let generation = self
            .generation
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(Error::CounterExhausted)?;
        let binding = Binding {
            owner: self.key,
            generation,
            kind,
            application,
        };
        self.generation = generation.get();
        self.binding = Some(binding);
        self.stage = Stage::Available;
        Ok(binding)
    }

    /// LOAD, QUERY, SEND and sensor operations use the same admission.
    pub fn admit(&mut self, binding: Binding<'a>) -> Result<Call<'a>, Error> {
        if self.stage != Stage::Available {
            return Err(Error::WrongStage { actual: self.stage });
        }
        if self.binding != Some(binding) {
            return Err(Error::StaleBinding);
        }
        self.in_flight = self
            .in_flight
            .checked_add(1)
            .ok_or(Error::CounterExhausted)?;
        Ok(Call { binding })
    }

    /// Completion is allowed during the fencing of already started calls.
    ///
    /// # Safety
    /// The caller has confirmed that this call and all of its memory accesses are complete.
    /// The return of an SCM error or success does not in itself prove this.
    pub unsafe fn finish(&mut self, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        if let Err(error) = self.check_finish(&call) {
            return Err((error, call));
        }
        self.in_flight -= 1;
        Ok(())
    }

    pub(crate) fn check_finish(&self, call: &Call<'a>) -> Result<(), Error> {
        if !matches!(self.stage, Stage::Available | Stage::Closing) {
            return Err(Error::WrongStage { actual: self.stage });
        }
        if self.binding != Some(call.binding) {
            return Err(Error::StaleBinding);
        }
        if self.in_flight == 0 {
            return Err(Error::StaleBinding);
        }
        Ok(())
    }

    /// First close the authorization, then wait for the completion of all calls.
    pub fn fence(&mut self) -> Result<(), Error> {
        if self.stage != Stage::Available {
            return Err(Error::WrongStage { actual: self.stage });
        }
        self.stage = Stage::Closing;
        Ok(())
    }

    pub fn revoke(&mut self) -> Result<(), Error> {
        if self.stage != Stage::Closing {
            return Err(Error::WrongStage { actual: self.stage });
        }
        if self.in_flight != 0 {
            return Err(Error::CallsInFlight);
        }
        self.stage = Stage::Revoked;
        Ok(())
    }

    /// Confirms the actual cleaning after the withdrawal.
    ///
    /// # Safety
    /// All participants, including TA and listeners, have terminated and will not be able to
    /// resume access to memory, bridges, DMA and other resources of this generation. Their
    /// cleaning is certified by the owner; no previous path can bypass the fence. The owner
    /// ensures the durability of the condition and the sole possession of the physical
    /// resource until these conditions are met.
    pub unsafe fn confirm_release(&mut self) -> Result<(), Error> {
        self.release_to(Stage::Unpublished)
    }

    /// An unknown outcome shuts down reuse forever.
    pub fn release_uncertain(&mut self) -> Result<(), Error> {
        self.release_to(Stage::ReleaseUncertain)
    }

    fn release_to(&mut self, next: Stage) -> Result<(), Error> {
        if self.stage != Stage::Revoked {
            return Err(Error::WrongStage { actual: self.stage });
        }
        self.binding = None;
        self.stage = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ::core::num::NonZeroU32;
    use super::*;
    extern crate std;

    fn owner(key: &OwnerKey) -> Owner<'_> {
        Owner::new(key).unwrap()
    }
    fn app() -> ApplicationId {
        ApplicationId(NonZeroU32::new(17).unwrap())
    }
    fn finish<'a>(owner: &mut Owner<'a>, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        // SAFETY: Test calls do not address TA or device memory.
        unsafe { owner.finish(call) }
    }
    fn confirm_release(owner: &mut Owner<'_>) -> Result<(), Error> {
        // SAFETY: The test model does not allocate hardware resources.
        unsafe { owner.confirm_release() }
    }

    #[test]
    fn fencing_waits_for_every_admitted_call_and_refuses_new_ones() {
        let key = OwnerKey::new();
        let mut owner = owner(&key);
        let binding = owner
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        assert_eq!(binding.kind(), ApplicationKind::named("example-ta"));
        assert_eq!(binding.application(), app());
        let first = owner.admit(binding).unwrap();
        let second = owner.admit(binding).unwrap();
        owner.fence().unwrap();
        assert!(matches!(
            owner.admit(binding),
            Err(Error::WrongStage {
                actual: Stage::Closing
            })
        ));
        assert_eq!(owner.revoke(), Err(Error::CallsInFlight));
        finish(&mut owner, second).unwrap();
        assert_eq!(owner.revoke(), Err(Error::CallsInFlight));
        finish(&mut owner, first).unwrap();
        owner.revoke().unwrap();
        assert_eq!(owner.stage(), Stage::Revoked);
    }

    #[test]
    fn same_application_id_never_revives_an_old_binding() {
        let key = OwnerKey::new();
        let mut owner = owner(&key);
        let old = owner
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        owner.fence().unwrap();
        owner.revoke().unwrap();
        confirm_release(&mut owner).unwrap();
        let current = owner
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        assert_ne!(old, current);
        assert!(matches!(owner.admit(old), Err(Error::StaleBinding)));
        assert!(owner.admit(current).is_ok());
    }

    #[test]
    fn foreign_owner_cannot_finish_a_call() {
        let first_key = OwnerKey::new();
        let second_key = OwnerKey::new();
        let mut first = owner(&first_key);
        let mut second = owner(&second_key);
        let a = first
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let b = second
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let call = first.admit(a).unwrap();
        assert!(second.admit(b).is_ok());
        let (error, call) = finish(&mut second, call).unwrap_err();
        assert_eq!(error, Error::StaleBinding);
        assert_eq!(first.in_flight(), 1);
        assert_eq!(second.in_flight(), 1);
        first.fence().unwrap();
        assert_eq!(first.revoke(), Err(Error::CallsInFlight));
        finish(&mut first, call).unwrap();
        first.revoke().unwrap();
    }

    #[test]
    fn uncertain_release_permanently_blocks_republication() {
        let key = OwnerKey::new();
        let mut owner = owner(&key);
        owner
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        owner.fence().unwrap();
        owner.revoke().unwrap();
        owner.release_uncertain().unwrap();
        assert_eq!(
            owner.publish(ApplicationKind::named("example-ta"), app()),
            Err(Error::WrongStage {
                actual: Stage::ReleaseUncertain
            })
        );
        assert_eq!(
            confirm_release(&mut owner),
            Err(Error::WrongStage {
                actual: Stage::ReleaseUncertain
            })
        );
    }

    #[test]
    fn counters_never_wrap_or_create_a_false_admission() {
        let key = OwnerKey::new();
        let mut owner = owner(&key);
        owner.generation = u64::MAX;
        assert_eq!(
            owner.publish(ApplicationKind::named("example-ta"), app()),
            Err(Error::CounterExhausted)
        );
        assert_eq!(owner.stage(), Stage::Unpublished);
        owner.generation = 0;
        let binding = owner
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        owner.in_flight = u32::MAX;
        assert!(matches!(owner.admit(binding), Err(Error::CounterExhausted)));
        assert_eq!(owner.in_flight(), u32::MAX);
    }

    #[test]
    fn teardown_cannot_skip_fencing_or_revocation() {
        let key = OwnerKey::new();
        let mut owner = owner(&key);
        owner
            .publish(ApplicationKind::named("other-ta"), app())
            .unwrap();
        assert_eq!(
            owner.revoke(),
            Err(Error::WrongStage {
                actual: Stage::Available
            })
        );
        assert_eq!(
            confirm_release(&mut owner),
            Err(Error::WrongStage {
                actual: Stage::Available
            })
        );
        owner.fence().unwrap();
        assert_eq!(
            confirm_release(&mut owner),
            Err(Error::WrongStage {
                actual: Stage::Closing
            })
        );
    }

    #[test]
    fn key_cannot_be_claimed_twice_even_after_owner_is_dropped() {
        let key = OwnerKey::new();
        let first = owner(&key);
        assert!(matches!(Owner::new(&key), Err(Error::OwnerAlreadyClaimed)));
        drop(first);
        assert!(matches!(Owner::new(&key), Err(Error::OwnerAlreadyClaimed)));
    }

    #[test]
    fn model_types_are_send_and_sync() {
        fn require_send_sync<T: Send + Sync>() {}
        require_send_sync::<OwnerKey>();
        require_send_sync::<Owner<'_>>();
        require_send_sync::<Binding<'_>>();
        require_send_sync::<Call<'_>>();
    }

    #[test]
    fn concurrent_claims_have_exactly_one_winner() {
        let key = OwnerKey::new();
        let barrier = std::sync::Barrier::new(8);
        let winners = std::thread::scope(|scope| {
            let handles: std::vec::Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        Owner::new(&key).is_ok()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .filter(|won| *won)
                .count()
        });
        assert_eq!(winners, 1);
        assert!(matches!(Owner::new(&key), Err(Error::OwnerAlreadyClaimed)));
    }

    #[test]
    fn wrong_stage_returns_ticket_for_its_actual_owner() {
        let first_key = OwnerKey::new();
        let second_key = OwnerKey::new();
        let mut first = owner(&first_key);
        let mut second = owner(&second_key);
        let binding = first
            .publish(ApplicationKind::named("example-ta"), app())
            .unwrap();
        let call = first.admit(binding).unwrap();
        let (error, call) = finish(&mut second, call).unwrap_err();
        assert_eq!(
            error,
            Error::WrongStage {
                actual: Stage::Unpublished
            }
        );
        finish(&mut first, call).unwrap();
        assert_eq!(first.in_flight(), 0);
    }
}
