#[allow(dead_code)]
#[path = "../kernel/shared/dispatch/mod.rs"]
mod dispatch;

use dispatch::{Authority, Invocation, Outcome, RetainedBuffers};
use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

struct TestAuthority {
    in_flight: Cell<u32>,
    fenced: Cell<bool>,
    ticket_drops: Arc<AtomicUsize>,
}

struct TestTicket(Arc<AtomicUsize>);

impl Drop for TestTicket {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl Authority for TestAuthority {
    type Ticket = TestTicket;
    type Binding = &'static str;
    type AdmissionError = ();
    type FinishError = ();
    type FenceError = ();

    fn admit(&self) -> Result<TestTicket, ()> {
        if self.fenced.get() {
            return Err(());
        }
        self.in_flight.set(self.in_flight.get() + 1);
        Ok(TestTicket(self.ticket_drops.clone()))
    }
    fn binding(&self, _: &TestTicket) -> &'static str {
        "non-biometric-service"
    }
    fn uncertain(&self, _: &TestTicket) -> Result<(), ()> {
        self.fenced.set(true);
        Ok(())
    }
    unsafe fn finish(&self, _: TestTicket) -> Result<(), ()> {
        self.in_flight.set(self.in_flight.get() - 1);
        Ok(())
    }
}

struct TestBuffers(Arc<AtomicUsize>);

impl Drop for TestBuffers {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

// SAFETY: The test area is not transferred to devices and has no external links.
unsafe impl RetainedBuffers for TestBuffers {}

#[test]
fn unknown_call_retains_resources_and_blocks_new_admission() {
    let ticket_drops = Arc::new(AtomicUsize::new(0));
    let authority = TestAuthority {
        in_flight: Cell::new(0),
        fenced: Cell::new(false),
        ticket_drops: ticket_drops.clone(),
    };
    let drops = Arc::new(AtomicUsize::new(0));
    let outcome = unsafe {
        dispatch::dispatch(&authority, TestBuffers(drops.clone()), |binding, _| {
            assert_eq!(binding, "non-biometric-service");
            Invocation::Unknown(42)
        })
    }
    .unwrap();
    let Outcome::Unknown(pending) = outcome else {
        panic!("ожидался неизвестный исход")
    };
    assert_eq!(*pending.result(), 42);
    assert_eq!(pending.fence_error(), None);
    drop(pending);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert_eq!(authority.in_flight.get(), 1);
    assert_eq!(ticket_drops.load(Ordering::SeqCst), 0);
    let next = unsafe {
        dispatch::dispatch(&authority, TestBuffers(drops.clone()), |_, _| {
            Invocation::Completed(())
        })
    };
    assert!(matches!(
        next,
        Err(dispatch::DispatchError::Admission { .. })
    ));
    drop(next);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn panic_during_invoke_never_drops_ticket_or_buffers() {
    let ticket_drops = Arc::new(AtomicUsize::new(0));
    let authority = TestAuthority {
        in_flight: Cell::new(0),
        fenced: Cell::new(false),
        ticket_drops: ticket_drops.clone(),
    };
    let drops = Arc::new(AtomicUsize::new(0));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _: Result<Outcome<(), _, _, _>, _> = unsafe {
            dispatch::dispatch(&authority, TestBuffers(drops.clone()), |_, _| {
                panic!("обрыв вызова")
            })
        };
    }));
    assert!(result.is_err());
    assert_eq!(authority.in_flight.get(), 1);
    assert!(authority.fenced.get());
    assert_eq!(ticket_drops.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    let next = unsafe {
        dispatch::dispatch(&authority, TestBuffers(drops.clone()), |_, _| {
            Invocation::Completed(())
        })
    };
    assert!(matches!(
        next,
        Err(dispatch::DispatchError::Admission { .. })
    ));
}

#[test]
fn completed_call_returns_buffers_and_finishes_admission() {
    let ticket_drops = Arc::new(AtomicUsize::new(0));
    let authority = TestAuthority {
        in_flight: Cell::new(0),
        fenced: Cell::new(false),
        ticket_drops: ticket_drops.clone(),
    };
    let drops = Arc::new(AtomicUsize::new(0));
    let outcome = unsafe {
        dispatch::dispatch(&authority, TestBuffers(drops.clone()), |_, _| {
            Invocation::Completed(7)
        })
    }
    .unwrap();
    assert!(matches!(outcome, Outcome::Completed { result: 7, .. }));
    assert_eq!(authority.in_flight.get(), 0);
    assert!(!authority.fenced.get());
    assert_eq!(ticket_drops.load(Ordering::SeqCst), 1);
    drop(outcome);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}
