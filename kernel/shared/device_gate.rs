//! Linking platform-device without assumptions about the readiness of TA.

use core::sync::atomic::{AtomicBool, Ordering};

/// Key for the sole device registry. Once claimed, it cannot be claimed again.
pub struct GateKey(AtomicBool);

impl GateKey {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }
}

/// A generation is tied to a registry's identity, not just a number.
#[derive(Clone, Copy)]
pub struct Epoch<'a> {
    key: &'a GateKey,
    serial: u64,
}

impl core::fmt::Debug for Epoch<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Epoch")
            .field("serial", &self.serial)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Epoch<'_> {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.key, other.key) && self.serial == other.serial
    }
}

impl Eq for Epoch<'_> {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage<'a> {
    Unbound,
    Bound(Epoch<'a>),
    Closing(Epoch<'a>),
    /// No admitted calls remain, but resource release has not been confirmed.
    Drained(Epoch<'a>),
    Uncertain(Epoch<'a>),
    Exhausted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    AlreadyBound,
    Unbound,
    Stale,
    Exhausted,
    AlreadyClaimed,
    Closing,
    Drained,
    CallsInFlight,
    Uncertain,
    CounterExhausted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transition {
    Bind,
    Unbind,
    Release,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Release {
    Confirmed,
    Unknown,
}

/// Single-use admission token tied to the registry and device generation.
#[must_use]
pub struct Call<'a> {
    key: &'a GateKey,
    epoch: Epoch<'a>,
}

/// Operations over the gate are carried out under the general lock of the owner.
pub struct Gate<'a> {
    key: &'a GateKey,
    stage: Stage<'a>,
    next: u64,
    in_flight: u32,
}

impl<'a> Gate<'a> {
    pub(crate) fn stage(&self) -> Stage<'a> {
        self.stage
    }
    pub fn new(key: &'a GateKey) -> Result<Self, Error> {
        key.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| Error::AlreadyClaimed)?;
        Ok(Self {
            key,
            stage: Stage::Unbound,
            next: 1,
            in_flight: 0,
        })
    }

    pub fn may_advance(&self, transition: Transition) -> bool {
        matches!(
            (self.stage, transition),
            (Stage::Unbound, Transition::Bind)
                | (Stage::Bound(_) | Stage::Closing(_), Transition::Unbind)
                | (Stage::Drained(_), Transition::Release)
        )
    }

    pub fn bind(&mut self) -> Result<Epoch<'a>, Error> {
        if !self.may_advance(Transition::Bind) {
            return Err(match self.stage {
                Stage::Bound(_) => Error::AlreadyBound,
                Stage::Closing(_) => Error::Closing,
                Stage::Drained(_) => Error::Drained,
                Stage::Uncertain(_) => Error::Uncertain,
                Stage::Exhausted => Error::Exhausted,
                Stage::Unbound => unreachable!(),
            });
        }
        let epoch = Epoch {
            key: self.key,
            serial: self.next,
        };
        let Some(next) = self.next.checked_add(1) else {
            self.stage = Stage::Exhausted;
            return Err(Error::Exhausted);
        };
        self.next = next;
        self.stage = Stage::Bound(epoch);
        Ok(epoch)
    }

    pub fn current(&self) -> Result<Epoch<'a>, Error> {
        match self.stage {
            Stage::Bound(epoch) => Ok(epoch),
            Stage::Closing(_) => Err(Error::Closing),
            Stage::Drained(_) => Err(Error::Drained),
            Stage::Uncertain(_) => Err(Error::Uncertain),
            Stage::Unbound => Err(Error::Unbound),
            Stage::Exhausted => Err(Error::Exhausted),
        }
    }

    pub fn check(&self, epoch: Epoch<'_>) -> Result<(), Error> {
        if self.current()? == epoch {
            Ok(())
        } else {
            Err(Error::Stale)
        }
    }

    pub fn unbind(&mut self, epoch: Epoch<'_>) -> Result<(), Error> {
        if !self.may_advance(Transition::Unbind) {
            return Err(match self.stage {
                Stage::Unbound => Error::Unbound,
                Stage::Exhausted => Error::Exhausted,
                Stage::Uncertain(_) => Error::Uncertain,
                Stage::Drained(_) => Error::Drained,
                Stage::Bound(_) | Stage::Closing(_) => unreachable!(),
            });
        }
        let active = match self.stage {
            Stage::Bound(active) | Stage::Closing(active) => active,
            _ => unreachable!(),
        };
        if active != epoch {
            return Err(Error::Stale);
        }
        self.stage = Stage::Closing(active);
        if self.in_flight != 0 {
            return Err(Error::CallsInFlight);
        }
        self.stage = Stage::Drained(active);
        Ok(())
    }

    /// Confirms the completion of cleanup of this generation and allows a new bind.
    ///
    /// # Safety
    /// The owner must independently establish that all admitted calls have completed and that
    /// the TA, IRQs, SHM bridges, DMA, devres, and any other participants have stopped using
    /// the generation's resources and cannot resume access. Verify that each participant was
    /// either uninvolved or cleaned up correctly. The absence of tickets alone is
    /// insufficient. The sole long-lived owner must preserve these guarantees until the next
    /// bind.
    pub unsafe fn confirm_release(&mut self, epoch: Epoch<'_>) -> Result<(), Error> {
        self.release(epoch, Release::Confirmed)
    }

    /// An unknown cleanup outcome permanently blocks rebinding.
    pub fn release_unknown(&mut self, epoch: Epoch<'_>) -> Result<(), Error> {
        self.release(epoch, Release::Unknown)
    }

    fn release(&mut self, epoch: Epoch<'_>, outcome: Release) -> Result<(), Error> {
        if !self.may_advance(Transition::Release) {
            return Err(match self.stage {
                Stage::Unbound => Error::Unbound,
                Stage::Bound(_) => Error::AlreadyBound,
                Stage::Closing(_) => Error::Closing,
                Stage::Uncertain(_) => Error::Uncertain,
                Stage::Exhausted => Error::Exhausted,
                Stage::Drained(_) => unreachable!(),
            });
        }
        let Stage::Drained(active) = self.stage else {
            unreachable!()
        };
        if active != epoch {
            return Err(Error::Stale);
        }
        self.stage = match outcome {
            Release::Confirmed => Stage::Unbound,
            Release::Unknown => Stage::Uncertain(active),
        };
        Ok(())
    }

    /// The call receives the ticket under the same lock as the unbind.
    pub fn admit(&mut self, epoch: Epoch<'_>) -> Result<Call<'a>, Error> {
        self.check(epoch)?;
        let active = self.current()?;
        self.in_flight = self
            .in_flight
            .checked_add(1)
            .ok_or(Error::CounterExhausted)?;
        Ok(Call {
            key: self.key,
            epoch: active,
        })
    }

    /// Accept completion only for a call from this registry and the current generation.
    ///
    /// # Safety
    /// The caller must establish that the operation associated with this ticket has finished
    /// and that no participant can access its resources again. An errno or a return from SCM
    /// is insufficient. If the outcome is unknown, preserve the admission ticket or report the
    /// uncertainty through `uncertain`.
    pub unsafe fn finish(&mut self, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        if let Err(error) = self.check_finish(&call) {
            return Err((error, call));
        }
        self.in_flight -= 1;
        if self.in_flight == 0 {
            if let Stage::Closing(epoch) = self.stage {
                self.stage = Stage::Drained(epoch);
            }
        }
        Ok(())
    }

    pub(crate) fn check_finish(&self, call: &Call<'a>) -> Result<(), Error> {
        if !core::ptr::eq(self.key, call.key) {
            return Err(Error::Stale);
        }
        let active = match self.stage {
            Stage::Bound(epoch) | Stage::Closing(epoch) | Stage::Uncertain(epoch) => epoch,
            _ => return Err(Error::Stale),
        };
        if active != call.epoch || self.in_flight == 0 {
            return Err(Error::Stale);
        }
        Ok(())
    }

    /// An unknown completion outcome permanently prevents reuse of the registry.
    pub fn uncertain(&mut self, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        self.mark_uncertain(&call).map_err(|error| (error, call))
    }

    pub(crate) fn mark_uncertain(&mut self, call: &Call<'a>) -> Result<(), Error> {
        if !core::ptr::eq(self.key, call.key) {
            return Err(Error::Stale);
        }
        match self.stage {
            Stage::Bound(epoch) | Stage::Closing(epoch) | Stage::Uncertain(epoch)
                if epoch == call.epoch && self.in_flight != 0 =>
            {
                self.stage = Stage::Uncertain(epoch);
                Ok(())
            }
            _ => Err(Error::Stale),
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::sync::{Arc, Barrier, Mutex};

    fn confirm(gate: &mut Gate<'_>, epoch: Epoch<'_>) -> Result<(), Error> {
        // SAFETY: The test book does not open the machine and does not own the resources.
        unsafe { gate.confirm_release(epoch) }
    }

    fn finish_fake<'a>(gate: &mut Gate<'a>, call: Call<'a>) -> Result<(), (Error, Call<'a>)> {
        // SAFETY: Test calls do not address hardware resources.
        unsafe { gate.finish(call) }
    }

    #[test]
    fn old_file_never_revives_after_rebind() {
        let key = GateKey::new();
        let mut gate = Gate::new(&key).unwrap();
        assert_eq!(gate.current(), Err(Error::Unbound));
        let first = gate.bind().unwrap();
        assert_eq!(gate.bind(), Err(Error::AlreadyBound));
        gate.unbind(first).unwrap();
        assert_eq!(gate.check(first), Err(Error::Drained));
        confirm(&mut gate, first).unwrap();
        let second = gate.bind().unwrap();
        assert_ne!(first, second);
        assert_eq!(gate.check(first), Err(Error::Stale));
        assert_eq!(gate.unbind(first), Err(Error::Stale));
        assert_eq!(gate.check(second), Ok(()));
    }

    #[test]
    fn simulated_copy_rechecks_epoch_after_rebind() {
        use std::sync::mpsc;

        let key = std::boxed::Box::leak(std::boxed::Box::new(GateKey::new()));
        let gate = Arc::new(Mutex::new(Gate::new(key).unwrap()));
        let epoch = gate.lock().unwrap().bind().unwrap();
        let (copy_started_tx, copy_started_rx) = mpsc::channel();
        let (copy_done_tx, copy_done_rx) = mpsc::channel();
        let reader_gate = Arc::clone(&gate);
        let reader = std::thread::spawn(move || {
            assert_eq!(reader_gate.lock().unwrap().check(epoch), Ok(()));
            copy_started_tx.send(()).unwrap();
            copy_done_rx.recv().unwrap();
            reader_gate.lock().unwrap().check(epoch)
        });
        copy_started_rx.recv().unwrap();
        {
            let mut guard = gate.lock().unwrap();
            guard.unbind(epoch).unwrap();
            confirm(&mut guard, epoch).unwrap();
            assert_ne!(guard.bind().unwrap(), epoch);
        }
        copy_done_tx.send(()).unwrap();
        assert_eq!(reader.join().unwrap(), Err(Error::Stale));
    }

    #[test]
    fn epoch_never_wraps() {
        let key = GateKey::new();
        let mut gate = Gate {
            key: &key,
            stage: Stage::Unbound,
            next: u64::MAX,
            in_flight: 0,
        };
        assert_eq!(gate.bind(), Err(Error::Exhausted));
        assert_eq!(gate.current(), Err(Error::Exhausted));
        assert_eq!(gate.bind(), Err(Error::Exhausted));
    }

    #[test]
    fn simultaneous_probes_publish_only_one_binding() {
        let key = std::boxed::Box::leak(std::boxed::Box::new(GateKey::new()));
        let gate = Arc::new(Mutex::new(Gate::new(key).unwrap()));
        let barrier = Arc::new(Barrier::new(8));
        let threads: std::vec::Vec<_> = (0..8)
            .map(|_| {
                let gate = Arc::clone(&gate);
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    gate.lock().unwrap().bind().is_ok()
                })
            })
            .collect();
        let successes = threads
            .into_iter()
            .map(|t| t.join().unwrap())
            .filter(|ok| *ok)
            .count();
        assert_eq!(successes, 1);
    }

    #[test]
    fn unbind_closes_admission_and_waits_for_started_calls() {
        let key = GateKey::new();
        let mut gate = Gate::new(&key).unwrap();
        let epoch = gate.bind().unwrap();
        let call = gate.admit(epoch).unwrap();
        assert_eq!(gate.unbind(epoch), Err(Error::CallsInFlight));
        assert!(matches!(gate.admit(epoch), Err(Error::Closing)));
        assert!(matches!(gate.bind(), Err(Error::Closing)));
        assert!(finish_fake(&mut gate, call).is_ok());
        assert_eq!(gate.bind(), Err(Error::Drained));
        assert_eq!(gate.unbind(epoch), Err(Error::Drained));
        confirm(&mut gate, epoch).unwrap();
        assert_ne!(gate.bind().unwrap(), epoch);
    }

    #[test]
    fn last_call_drains_but_does_not_confirm_resource_release() {
        let key = GateKey::new();
        let mut gate = Gate::new(&key).unwrap();
        let epoch = gate.bind().unwrap();
        let first = gate.admit(epoch).unwrap();
        let second = gate.admit(epoch).unwrap();
        assert_eq!(gate.unbind(epoch), Err(Error::CallsInFlight));
        assert_eq!(confirm(&mut gate, epoch), Err(Error::Closing));
        finish_fake(&mut gate, first).ok().unwrap();
        assert_eq!(gate.bind(), Err(Error::Closing));
        finish_fake(&mut gate, second).ok().unwrap();
        assert_eq!(gate.bind(), Err(Error::Drained));
        assert!(matches!(gate.admit(epoch), Err(Error::Drained)));
        confirm(&mut gate, epoch).unwrap();
        assert_ne!(gate.bind().unwrap(), epoch);
    }

    #[test]
    fn unknown_release_cannot_reopen_the_device() {
        let key = GateKey::new();
        let mut gate = Gate::new(&key).unwrap();
        let epoch = gate.bind().unwrap();
        gate.unbind(epoch).unwrap();
        gate.release_unknown(epoch).unwrap();
        assert_eq!(gate.bind(), Err(Error::Uncertain));
        assert_eq!(confirm(&mut gate, epoch), Err(Error::Uncertain));
    }

    #[test]
    fn uncertain_call_during_closing_cannot_be_drained_by_other_calls() {
        let key = GateKey::new();
        let mut gate = Gate::new(&key).unwrap();
        let epoch = gate.bind().unwrap();
        let unknown = gate.admit(epoch).unwrap();
        let completed = gate.admit(epoch).unwrap();
        assert_eq!(gate.unbind(epoch), Err(Error::CallsInFlight));
        assert!(gate.uncertain(unknown).is_ok());
        assert!(finish_fake(&mut gate, completed).is_ok());
        assert_eq!(confirm(&mut gate, epoch), Err(Error::Uncertain));
        assert_eq!(gate.bind(), Err(Error::Uncertain));
    }

    #[test]
    fn foreign_epoch_cannot_confirm_release() {
        let first_key = GateKey::new();
        let second_key = GateKey::new();
        let mut first = Gate::new(&first_key).unwrap();
        let mut second = Gate::new(&second_key).unwrap();
        let epoch = first.bind().unwrap();
        let foreign = second.bind().unwrap();
        first.unbind(epoch).unwrap();
        assert_eq!(confirm(&mut first, foreign), Err(Error::Stale));
        assert_eq!(first.bind(), Err(Error::Drained));
        confirm(&mut first, epoch).unwrap();
    }

    #[test]
    fn unknown_never_allows_unbind_or_rebind() {
        let key = GateKey::new();
        let mut gate = Gate::new(&key).unwrap();
        let epoch = gate.bind().unwrap();
        let call = gate.admit(epoch).unwrap();
        assert!(gate.uncertain(call).is_ok());
        assert_eq!(gate.unbind(epoch), Err(Error::Uncertain));
        assert!(matches!(gate.admit(epoch), Err(Error::Uncertain)));
        assert_eq!(gate.bind(), Err(Error::Uncertain));
    }

    #[test]
    fn foreign_call_returns_to_its_original_book() {
        let first_key = GateKey::new();
        let second_key = GateKey::new();
        let mut first = Gate::new(&first_key).unwrap();
        let mut second = Gate::new(&second_key).unwrap();
        let first_epoch = first.bind().unwrap();
        let second_epoch = second.bind().unwrap();
        let call = first.admit(first_epoch).unwrap();
        let (_, call) = finish_fake(&mut second, call).err().unwrap();
        assert!(finish_fake(&mut first, call).is_ok());
        assert_eq!(first.unbind(first_epoch), Ok(()));
        assert_eq!(second.unbind(second_epoch), Ok(()));
    }

    #[test]
    fn same_number_from_another_book_never_authorizes_or_unbinds() {
        let first_key = GateKey::new();
        let second_key = GateKey::new();
        let mut first = Gate::new(&first_key).unwrap();
        let mut second = Gate::new(&second_key).unwrap();
        let first_epoch = first.bind().unwrap();
        let second_epoch = second.bind().unwrap();
        assert_eq!(second.check(first_epoch), Err(Error::Stale));
        assert!(matches!(second.admit(first_epoch), Err(Error::Stale)));
        assert_eq!(second.unbind(first_epoch), Err(Error::Stale));
        assert_eq!(second.check(second_epoch), Ok(()));
    }

    #[test]
    fn static_book_and_epoch_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<GateKey>();
        assert_send_sync::<Gate<'static>>();
        assert_send_sync::<Epoch<'static>>();
        assert_send_sync::<Call<'static>>();
    }

    #[test]
    fn admission_counter_does_not_wrap() {
        let key = GateKey::new();
        let mut gate = Gate::new(&key).unwrap();
        let epoch = gate.bind().unwrap();
        gate.in_flight = u32::MAX;
        assert!(matches!(gate.admit(epoch), Err(Error::CounterExhausted)));
        assert_eq!(gate.in_flight, u32::MAX);
    }

    #[test]
    fn key_cannot_be_reused_after_book_is_dropped() {
        let key = GateKey::new();
        drop(Gate::new(&key).unwrap());
        assert!(matches!(Gate::new(&key), Err(Error::AlreadyClaimed)));
    }

    #[test]
    fn lost_call_never_confirms_unbind() {
        let key = GateKey::new();
        let mut gate = Gate::new(&key).unwrap();
        let epoch = gate.bind().unwrap();
        let _lost = gate.admit(epoch).unwrap();
        assert_eq!(gate.unbind(epoch), Err(Error::CallsInFlight));
        assert_eq!(gate.unbind(epoch), Err(Error::CallsInFlight));
        assert!(matches!(gate.bind(), Err(Error::Closing)));
    }

    #[test]
    fn unbind_waits_for_call_running_in_another_thread() {
        use std::sync::mpsc;

        let key = std::boxed::Box::leak(std::boxed::Box::new(GateKey::new()));
        let gate = Arc::new(Mutex::new(Gate::new(key).unwrap()));
        let epoch = gate.lock().unwrap().bind().unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (finish_tx, finish_rx) = mpsc::channel();
        let worker_gate = Arc::clone(&gate);
        let worker = std::thread::spawn(move || {
            let call = worker_gate.lock().unwrap().admit(epoch).unwrap();
            started_tx.send(()).unwrap();
            finish_rx.recv().unwrap();
            assert!(finish_fake(&mut worker_gate.lock().unwrap(), call).is_ok());
        });
        started_rx.recv().unwrap();
        {
            let mut guard = gate.lock().unwrap();
            assert_eq!(guard.unbind(epoch), Err(Error::CallsInFlight));
            assert!(matches!(guard.admit(epoch), Err(Error::Closing)));
        }
        finish_tx.send(()).unwrap();
        worker.join().unwrap();
        let mut gate = gate.lock().unwrap();
        assert_eq!(gate.bind(), Err(Error::Drained));
        assert_eq!(confirm(&mut gate, epoch), Ok(()));
    }
}
