#[allow(dead_code)]
#[path = "../kernel/shared/dispatch/mod.rs"]
mod dispatch;
#[allow(dead_code)]
#[path = "../kernel/shared/application_owner.rs"]
mod core;
#[allow(dead_code)]
#[path = "../kernel/shared/application_sessions.rs"]
mod sessions;
#[allow(dead_code, unused_imports)]
#[path = "../src/lifecycle/mod.rs"]
mod lifecycle;
#[allow(dead_code, unused_imports)]
#[path = "../src/qsee/mod.rs"]
mod qsee;
#[allow(dead_code, unused_imports)]
#[path = "../src/executor/mod.rs"]
mod executor;
#[path = "../src/contract/mod.rs"]
mod contract;
#[path = "../src/session_admission.rs"]
mod session_admission;
#[path = "../src/session_admission_error.rs"]
mod session_admission_error;

use dispatch::{Authority, Outcome, RetainedBuffers};
use executor::{Backend, JointAuthority, JointState, LeaseSource, Listener, QseeAuthority, RegistryLock, SessionAuthority, TransportResult};
use std::sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}};

struct Ticket(Arc<AtomicUsize>);
impl Drop for Ticket { fn drop(&mut self) { self.0.fetch_sub(1, Ordering::SeqCst); } }
struct Book { state: Mutex<(usize, bool)>, pins: Arc<AtomicUsize> }
impl Authority for Book {
    type Ticket = Ticket;
    type Binding = u32;
    type AdmissionError = ();
    type FinishError = ();
    type FenceError = ();
    fn admit(&self) -> Result<Ticket, ()> {
        let mut state = self.state.lock().unwrap();
        if state.1 { return Err(()); }
        state.0 += 1;
        self.pins.fetch_add(1, Ordering::SeqCst);
        Ok(Ticket(self.pins.clone()))
    }
    fn binding(&self, _: &Ticket) -> u32 { 7 }
    fn uncertain(&self, _: &Ticket) -> Result<(), ()> { self.state.lock().unwrap().1 = true; Ok(()) }
    unsafe fn finish(&self, _: Ticket) -> Result<(), ()> { self.state.lock().unwrap().0 -= 1; Ok(()) }
}
unsafe impl QseeAuthority for Book {}

struct Memory(Arc<AtomicUsize>);
unsafe impl RetainedBuffers for Memory {}
impl Drop for Memory { fn drop(&mut self) { self.0.fetch_add(1, Ordering::SeqCst); } }

struct Echo;
impl Listener for Echo {
    type Request = u32;
    type Reply = u32;
    type Error = ();
    fn handle(&self, request: u32) -> Result<u32, ()> { Ok(request + 1) }
}
struct BackendStub(TransportResult<u32, &'static str>);
unsafe impl Backend<Memory, Echo> for BackendStub {
    type Binding = u32;
    type Reply = u32;
    type Error = &'static str;
    fn execute(&self, binding: u32, _: &Memory, listener: &Echo) -> TransportResult<u32, &'static str> {
        assert_eq!(binding, 7);
        assert_eq!(listener.handle(8), Ok(9));
        self.0
    }
}

#[test]
fn confirmed_and_rejected_before_dispatch_release_the_ticket() {
    for response in [TransportResult::Completed(9), TransportResult::NotSubmitted("bad")] {
        let pins = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));
        let book = Book { state: Mutex::new((0, false)), pins: pins.clone() };
        let outcome = unsafe { executor::execute(&book, Memory(drops.clone()), &BackendStub(response), &Echo) }.unwrap();
        assert!(matches!(outcome, Outcome::Completed { .. }));
        assert_eq!(pins.load(Ordering::SeqCst), 0);
        assert_eq!(*book.state.lock().unwrap(), (0, false));
        drop(outcome);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn lost_listener_or_transport_response_fences_and_retains_everything() {
    let pins = Arc::new(AtomicUsize::new(0));
    let drops = Arc::new(AtomicUsize::new(0));
    let book = Book { state: Mutex::new((0, false)), pins: pins.clone() };
    let outcome = unsafe { executor::execute(&book, Memory(drops.clone()), &BackendStub(TransportResult::Unknown("listener")), &Echo) }.unwrap();
    assert!(matches!(outcome, Outcome::Unknown(_)));
    drop(outcome);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert_eq!(*book.state.lock().unwrap(), (1, true));
}

struct LockedRegistry<'a>(Mutex<lifecycle::Registry<'a, 1, 1>>);
unsafe impl<'a> RegistryLock<'a, 1, 1> for LockedRegistry<'a> {
    fn with_registry<R>(&self, action: impl FnOnce(&mut lifecycle::Registry<'a, 1, 1>) -> R) -> R {
        action(&mut self.0.lock().unwrap())
    }
}

struct Leases(Arc<AtomicUsize>);
impl LeaseSource for Leases {
    type Lease = Ticket;
    fn acquire(&self) -> Option<Ticket> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Some(Ticket(self.0.clone()))
    }
}
unsafe impl lifecycle::ModuleLease for Ticket {}

struct WaitingListener {
    observed: std::sync::mpsc::Sender<u32>,
    answer: Mutex<std::sync::mpsc::Receiver<u32>>,
}
impl Listener for WaitingListener {
    type Request = u32;
    type Reply = u32;
    type Error = ();
    fn handle(&self, request: u32) -> Result<u32, ()> {
        self.observed.send(request).map_err(|_| ())?;
        self.answer.lock().unwrap().recv_timeout(std::time::Duration::from_secs(5)).map_err(|_| ())
    }
}

struct WaitingBackend<'a>(std::marker::PhantomData<&'a ()>);
unsafe impl<'a> Backend<Memory, WaitingListener> for WaitingBackend<'a> {
    type Binding = core::Binding<'a>;
    type Reply = u32;
    type Error = &'static str;
    fn execute(&self, binding: Self::Binding, _: &Memory, listener: &WaitingListener) -> TransportResult<u32, &'static str> {
        assert_eq!(binding.application().0.get(), 7);
        match listener.handle(12) {
            Ok(reply) => TransportResult::Completed(reply),
            Err(()) => TransportResult::Unknown("listener disconnected"),
        }
    }
}

#[test]
fn catalog_session_can_invoke_listener_and_close_twice() {
    use contract::{ApplicationBinding, ApplicationCatalog, ApplicationId};

    let keys = [core::OwnerKey::new()];
    let mut registry = lifecycle::Registry::<1, 1>::new(&keys);
    let app_id = core::ApplicationId(std::num::NonZeroU32::new(7).unwrap());
    let application = unsafe { registry.publish(core::ApplicationKind::named("service"), app_id) }.unwrap();
    let id = ApplicationId::new([1; 16]).unwrap();
    let bindings = [ApplicationBinding { id, target: application }];
    let catalog = ApplicationCatalog::new(&bindings).unwrap();
    let book = LockedRegistry(Mutex::new(registry));
    let mut file = lifecycle::FileContext::new();
    let pins = Arc::new(AtomicUsize::new(0));
    let leases = Leases(pins.clone());
    let drops = Arc::new(AtomicUsize::new(0));
    let (observed_tx, observed_rx) = std::sync::mpsc::channel();
    let (answer_tx, answer_rx) = std::sync::mpsc::channel();
    let listener = WaitingListener { observed: observed_tx, answer: Mutex::new(answer_rx) };

    for reply in [41, 42] {
        book.with_registry(|registry| unsafe {
            session_admission::open(id, &catalog, &mut file, registry, |_, _| true)
        }).unwrap();
        answer_tx.send(reply).unwrap();
        let authority = SessionAuthority::new(&book, file.session().unwrap(), &leases);
        let outcome = unsafe {
            executor::execute(&authority, Memory(drops.clone()), &WaitingBackend(std::marker::PhantomData), &listener)
        }.unwrap();
        assert_eq!(observed_rx.recv().unwrap(), 12);
        assert!(matches!(outcome, Outcome::Completed { result: Ok(value), .. } if value == reply));
        drop(outcome);
        book.with_registry(|registry| file.close(registry)).unwrap();
        assert!(file.session().is_none());
    }
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 2);
}

struct InterruptedBackend<'a>(std::marker::PhantomData<&'a ()>);
unsafe impl<'a> Backend<Memory, Echo> for InterruptedBackend<'a> {
    type Binding = core::Binding<'a>;
    type Reply = u32;
    type Error = ();
    fn execute(&self, _: Self::Binding, _: &Memory, _: &Echo) -> TransportResult<u32, ()> {
        panic!("обрыв транспорта после допуска")
    }
}

#[test]
fn listener_can_wait_without_holding_registry_lock_and_fence_waits_for_call() {
    let keys = [core::OwnerKey::new()];
    let mut registry = lifecycle::Registry::<1, 1>::new(&keys);
    let app = unsafe { registry.publish(core::ApplicationKind::named("non-biometric"), core::ApplicationId(std::num::NonZeroU32::new(7).unwrap())) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let book = LockedRegistry(Mutex::new(registry));
    let pins = Arc::new(AtomicUsize::new(0));
    let leases = Leases(pins.clone());
    let drops = Arc::new(AtomicUsize::new(0));
    let (observed_tx, observed_rx) = std::sync::mpsc::channel();
    let (answer_tx, answer_rx) = std::sync::mpsc::channel();
    let listener = WaitingListener { observed: observed_tx, answer: Mutex::new(answer_rx) };
    let wait = executor::ReplyWait::new();
    std::thread::scope(|scope| {
        let task = scope.spawn(|| {
            let authority = SessionAuthority::<_, _, 1, 1>::new(&book, &session, &leases);
            unsafe { executor::execute(&authority, Memory(drops.clone()), &WaitingBackend(std::marker::PhantomData), &listener) }.unwrap()
        });
        assert_eq!(observed_rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(), 12);
        assert!(wait.detach());
        assert_eq!(pins.load(Ordering::SeqCst), 1);
        assert_eq!(drops.load(Ordering::SeqCst), 0);
        {
            let mut book = book.0.try_lock().expect("ожидание listener не удерживает книгу");
            book.fence(&app).unwrap();
            assert!(book.revoke(&app).is_err());
        }
        answer_tx.send(99).unwrap();
        let outcome = task.join().unwrap();
        let Outcome::Completed { result: Ok(reply), buffers } = outcome else {
            panic!("expected confirmed completion");
        };
        assert_eq!(wait.deliver(reply, |_| panic!("detached waiter received a reply")), Err(99));
        drop(buffers);
    });
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    book.0.lock().unwrap().revoke(&app).unwrap();
}

#[test]
fn claiming_a_reply_wins_over_late_detach_and_duplicate_delivery() {
    let wait = executor::ReplyWait::new();
    let mut delivered = None;
    assert_eq!(wait.deliver(12, |reply| delivered = Some(reply)), Ok(()));
    assert_eq!(delivered, Some(12));
    assert!(!wait.detach());
    assert_eq!(wait.deliver(99, |_| panic!("duplicate delivery")), Err(99));
}

#[test]
fn disconnected_listener_fences_real_registry_and_retains_lease() {
    let keys = Box::leak(Box::new([core::OwnerKey::new()]));
    let mut registry = lifecycle::Registry::<1, 1>::new(keys);
    let app = unsafe { registry.publish(core::ApplicationKind::named("non-biometric"), core::ApplicationId(std::num::NonZeroU32::new(7).unwrap())) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let book = Box::leak(Box::new(LockedRegistry(Mutex::new(registry))));
    let pins = Arc::new(AtomicUsize::new(0));
    let leases = Leases(pins.clone());
    let drops = Arc::new(AtomicUsize::new(0));
    let (observed_tx, observed_rx) = std::sync::mpsc::channel();
    let (answer_tx, answer_rx) = std::sync::mpsc::channel();
    drop(answer_tx);
    let listener = WaitingListener { observed: observed_tx, answer: Mutex::new(answer_rx) };
    let authority = SessionAuthority::<_, _, 1, 1>::new(&*book, &session, &leases);
    let wait = executor::ReplyWait::new();
    assert!(wait.detach());
    let outcome = unsafe { executor::execute(&authority, Memory(drops.clone()), &WaitingBackend(std::marker::PhantomData), &listener) }.unwrap();
    assert_eq!(observed_rx.recv().unwrap(), 12);
    let Outcome::Unknown(pending) = outcome else { panic!("expected fenced call"); };
    assert_eq!(
        wait.deliver(*pending.result(), |_| panic!("detached waiter received an error")),
        Err(Err("listener disconnected")),
    );
    drop(pending);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert!(book.0.lock().unwrap().revoke(&app).is_err());
}

struct LockedJoint<'a>(Mutex<(lifecycle::Registry<'a, 2, 1>, qsee::resource::ResourceOwner<'a>)>);
unsafe impl<'a> JointState<'a, 2, 1> for LockedJoint<'a> {
    fn with_state<R>(&self, action: impl FnOnce(&mut lifecycle::Registry<'a, 2, 1>, &mut qsee::resource::ResourceOwner<'a>) -> R) -> R {
        let mut state = self.0.lock().unwrap();
        let (book, resource) = &mut *state;
        action(book, resource)
    }
}

#[test]
fn unknown_call_fences_shared_resource_and_rejects_another_application() {
    let keys = Box::leak(Box::new([core::OwnerKey::new(), core::OwnerKey::new()]));
    let key = Box::leak(Box::new(qsee::resource::ResourceKey::new()));
    let mut registry = lifecycle::Registry::<2, 1>::new(keys);
    let first = unsafe { registry.publish(core::ApplicationKind::named("first"), core::ApplicationId(std::num::NonZeroU32::new(7).unwrap())) }.unwrap();
    let second = unsafe { registry.publish(core::ApplicationKind::named("second"), core::ApplicationId(std::num::NonZeroU32::new(8).unwrap())) }.unwrap();
    let first_session = registry.open(&first).unwrap();
    let second_session = registry.open(&second).unwrap();
    unsafe { registry.authorize(&first_session) }.unwrap();
    unsafe { registry.authorize(&second_session) }.unwrap();
    let mut resource = unsafe { qsee::resource::ResourceOwner::claim(key) }.unwrap();
    resource.begin_registration().unwrap();
    unsafe { resource.registration_confirmed() }.unwrap();
    let state = Box::leak(Box::new(LockedJoint(Mutex::new((registry, resource)))));
    let pins = Arc::new(AtomicUsize::new(0));
    let leases = Leases(pins.clone());
    let drops = Arc::new(AtomicUsize::new(0));
    let (observed_tx, _) = std::sync::mpsc::channel();
    let (_, answer_rx) = std::sync::mpsc::channel();
    let listener = WaitingListener { observed: observed_tx, answer: Mutex::new(answer_rx) };
    let authority = JointAuthority::<_, _, 2, 1>::new(&*state, &first_session, &leases);
    let outcome = unsafe { executor::execute(&authority, Memory(drops.clone()), &WaitingBackend(std::marker::PhantomData), &listener) }.unwrap();
    assert!(matches!(outcome, Outcome::Unknown(_)));
    if let Outcome::Unknown(pending) = &outcome { assert!(pending.fence_error().is_none()); }
    drop(outcome);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert_eq!(state.0.lock().unwrap().1.stage(), qsee::resource::Stage::Fenced);
    let other = JointAuthority::<_, _, 2, 1>::new(&*state, &second_session, &leases);
    let rejected = unsafe { executor::execute(&other, Memory(drops.clone()), &WaitingBackend(std::marker::PhantomData), &listener) };
    assert!(matches!(rejected, Err(dispatch::DispatchError::Admission { .. })));
    drop(rejected);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn confirmed_joint_call_releases_both_admissions() {
    let keys = [core::OwnerKey::new(), core::OwnerKey::new()];
    let key = qsee::resource::ResourceKey::new();
    let mut registry = lifecycle::Registry::<2, 1>::new(&keys);
    let app = unsafe { registry.publish(core::ApplicationKind::named("first"), core::ApplicationId(std::num::NonZeroU32::new(7).unwrap())) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let mut resource = unsafe { qsee::resource::ResourceOwner::claim(&key) }.unwrap();
    resource.begin_registration().unwrap();
    unsafe { resource.registration_confirmed() }.unwrap();
    let state = LockedJoint(Mutex::new((registry, resource)));
    let pins = Arc::new(AtomicUsize::new(0));
    let leases = Leases(pins.clone());
    let drops = Arc::new(AtomicUsize::new(0));
    let (observed_tx, _observed_rx) = std::sync::mpsc::channel();
    let (answer_tx, answer_rx) = std::sync::mpsc::channel();
    answer_tx.send(22).unwrap();
    let listener = WaitingListener { observed: observed_tx, answer: Mutex::new(answer_rx) };
    let authority = JointAuthority::<_, _, 2, 1>::new(&state, &session, &leases);
    let outcome = unsafe { executor::execute(&authority, Memory(drops.clone()), &WaitingBackend(std::marker::PhantomData), &listener) }.unwrap();
    assert!(matches!(outcome, Outcome::Completed { result: Ok(22), .. }));
    drop(outcome);
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    let mut state = state.0.lock().unwrap();
    state.0.fence(&app).unwrap();
    state.0.revoke(&app).unwrap();
    state.1.begin_drain().unwrap();
    unsafe { state.1.begin_deletion() }.unwrap();
}

#[test]
fn interrupted_transport_fences_joint_book_and_keeps_pin_and_memory() {
    let keys = Box::leak(Box::new([core::OwnerKey::new(), core::OwnerKey::new()]));
    let key = Box::leak(Box::new(qsee::resource::ResourceKey::new()));
    let mut registry = lifecycle::Registry::<2, 1>::new(keys);
    let app = unsafe { registry.publish(core::ApplicationKind::named("first"), core::ApplicationId(std::num::NonZeroU32::new(7).unwrap())) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let mut resource = unsafe { qsee::resource::ResourceOwner::claim(key) }.unwrap();
    resource.begin_registration().unwrap();
    unsafe { resource.registration_confirmed() }.unwrap();
    let state = Box::leak(Box::new(LockedJoint(Mutex::new((registry, resource)))));
    let pins = Arc::new(AtomicUsize::new(0));
    let leases = Leases(pins.clone());
    let drops = Arc::new(AtomicUsize::new(0));
    let authority = JointAuthority::<_, _, 2, 1>::new(&*state, &session, &leases);
    let interrupted = std::panic::catch_unwind(|| {
        let _ = unsafe { executor::execute(&authority, Memory(drops.clone()), &InterruptedBackend(std::marker::PhantomData), &Echo) };
    });
    assert!(interrupted.is_err());
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    let mut state = state.0.lock().unwrap();
    assert_eq!(state.1.stage(), qsee::resource::Stage::Fenced);
    assert!(state.0.revoke(&app).is_err());
}

#[test]
fn joint_listener_wait_does_not_hold_book_and_drain_waits_for_completion() {
    let keys = [core::OwnerKey::new(), core::OwnerKey::new()];
    let key = qsee::resource::ResourceKey::new();
    let mut registry = lifecycle::Registry::<2, 1>::new(&keys);
    let app = unsafe { registry.publish(core::ApplicationKind::named("first"), core::ApplicationId(std::num::NonZeroU32::new(7).unwrap())) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let mut resource = unsafe { qsee::resource::ResourceOwner::claim(&key) }.unwrap();
    resource.begin_registration().unwrap();
    unsafe { resource.registration_confirmed() }.unwrap();
    let state = LockedJoint(Mutex::new((registry, resource)));
    let pins = Arc::new(AtomicUsize::new(0));
    let leases = Leases(pins.clone());
    let drops = Arc::new(AtomicUsize::new(0));
    let (observed_tx, observed_rx) = std::sync::mpsc::channel();
    let (answer_tx, answer_rx) = std::sync::mpsc::channel();
    let listener = WaitingListener { observed: observed_tx, answer: Mutex::new(answer_rx) };
    std::thread::scope(|scope| {
        let task = scope.spawn(|| {
            let authority = JointAuthority::<_, _, 2, 1>::new(&state, &session, &leases);
            unsafe { executor::execute(&authority, Memory(drops.clone()), &WaitingBackend(std::marker::PhantomData), &listener) }.unwrap()
        });
        assert_eq!(observed_rx.recv().unwrap(), 12);
        {
            let mut state = state.0.try_lock().expect("listener не удерживает книгу и ресурс");
            state.0.fence(&app).unwrap();
            state.1.begin_drain().unwrap();
            assert!(unsafe { state.1.begin_deletion() }.is_err());
            assert!(state.0.revoke(&app).is_err());
        }
        answer_tx.send(29).unwrap();
        let outcome = task.join().unwrap();
        assert!(matches!(outcome, Outcome::Completed { result: Ok(29), .. }));
        drop(outcome);
    });
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    let mut state = state.0.lock().unwrap();
    state.0.revoke(&app).unwrap();
    unsafe { state.1.begin_deletion() }.unwrap();
}
