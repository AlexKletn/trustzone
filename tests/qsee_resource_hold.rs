#[path = "../src/qsee/resource/mod.rs"]
mod resource;

use resource::{HeldResource, ResourceHold, ResourceKey};
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

#[derive(Debug)]
struct Memory(Arc<AtomicUsize>);

impl Drop for Memory {
    fn drop(&mut self) { self.0.fetch_add(1, Ordering::SeqCst); }
}

unsafe impl ResourceHold for Memory {}

#[test]
fn unknown_registration_retains_real_owner_after_context_drop() {
    static KEY: ResourceKey = ResourceKey::new();
    let drops = Arc::new(AtomicUsize::new(0));
    let mut held = unsafe { HeldResource::claim(&KEY, || Ok::<_, ()>(Memory(drops.clone()))) }.unwrap();
    assert_eq!(unsafe { held.resource() }.0.load(Ordering::SeqCst), 0);
    let failure = unsafe { held.register_bridge(|_| Err::<(), _>("lost reply")) };
    assert_eq!(failure, Err(resource::RegistrationError::Unknown("lost reply")));
    let retry = unsafe { held.register_bridge(|_| -> Result<(), ()> { panic!("unexpected retry") }) };
    assert_eq!(retry, Err(resource::RegistrationError::Ownership(resource::Error::WrongStage)));
    assert!(held.try_release().is_err());
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert!(unsafe { HeldResource::<Memory>::claim(&KEY, || -> Result<Memory, ()> { panic!("второе выделение запрещено") }) }.is_err());
    assert_eq!(drops.load(Ordering::SeqCst), 0);
}

#[test]
fn confirmed_cleanup_permits_resource_owner_to_be_released() {
    static KEY: ResourceKey = ResourceKey::new();
    let drops = Arc::new(AtomicUsize::new(0));
    let mut held = unsafe { HeldResource::claim(&KEY, || Ok::<_, ()>(Memory(drops.clone()))) }.unwrap();
    unsafe { held.owner().abort_unexposed() }.unwrap();
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    held.try_release().ok().unwrap();
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn repeated_bridge_lifecycle_waits_for_old_resource_drop() {
    static KEY: ResourceKey = ResourceKey::new();
    let drops = Arc::new(AtomicUsize::new(0));
    for cycle in 0..2 {
        let mut held = unsafe { HeldResource::claim(&KEY, || {
            assert_eq!(drops.load(Ordering::SeqCst), cycle);
            Ok::<_, ()>(Memory(drops.clone()))
        }) }.unwrap();
        unsafe { held.register_bridge(|_| Ok::<_, ()>(7)) }.unwrap();
        held.owner().begin_drain().unwrap();
        unsafe { held.delete_bridge(|_| Ok::<_, ()>(())) }.unwrap();
        assert!(matches!(
            unsafe { HeldResource::<Memory>::claim(&KEY, || -> Result<Memory, ()> { unreachable!() }) },
            Err(resource::CreateError::Ownership(resource::Error::AlreadyClaimed)),
        ));
        held.try_release().ok().unwrap();
    }
    assert_eq!(drops.load(Ordering::SeqCst), 2);
}

#[test]
fn interruption_during_registration_cannot_destroy_exposed_memory() {
    static KEY: ResourceKey = ResourceKey::new();
    let drops = Arc::new(AtomicUsize::new(0));
    let result = std::panic::catch_unwind(|| {
        let mut held = unsafe { HeldResource::claim(&KEY, || Ok::<_, ()>(Memory(drops.clone()))) }.unwrap();
        held.owner().begin_registration().unwrap();
        panic!("потеря управления после начала регистрации");
    });
    assert!(result.is_err());
    assert_eq!(drops.load(Ordering::SeqCst), 0);
}

#[test]
fn retirement_waits_for_calls_and_retains_resources_when_bridge_reply_is_lost() {
    static KEY: ResourceKey = ResourceKey::new();
    let drops = Arc::new(AtomicUsize::new(0));
    let mut held = unsafe { HeldResource::claim(&KEY, || Ok::<_, ()>(Memory(drops.clone()))) }.unwrap();
    unsafe { held.register_bridge(|_| Ok::<_, ()>(7)) }.unwrap();
    let call = held.owner().admit().unwrap();
    held.owner().begin_drain().unwrap();
    let early = unsafe { held.delete_bridge(|_| -> Result<(), ()> { panic!("active call") }) };
    assert_eq!(early, Err(resource::DeletionError::Ownership(resource::Error::CallsInFlight)));
    unsafe { held.owner().finish(call) }.unwrap();
    let lost = unsafe { held.delete_bridge(|_| Err("lost reply")) };
    assert_eq!(lost, Err(resource::DeletionError::Unknown("lost reply")));
    assert_eq!(held.owner().stage(), resource::Stage::Fenced);
    drop(held);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
}

#[test]
fn ownership_is_claimed_before_factory_can_touch_the_pool() {
    static KEY: ResourceKey = ResourceKey::new();
    let (started_send, started_receive) = std::sync::mpsc::channel();
    let (release_send, release_receive) = std::sync::mpsc::channel();
    let drops = Arc::new(AtomicUsize::new(0));
    std::thread::scope(|scope| {
        let first_drops = drops.clone();
        let first = scope.spawn(move || {
            let mut owner = unsafe { HeldResource::claim(&KEY, || {
                started_send.send(()).unwrap();
                release_receive.recv().unwrap();
                Ok::<_, ()>(Memory(first_drops))
            }) }.unwrap();
            unsafe { owner.owner().abort_unexposed() }.unwrap();
        });
        started_receive.recv().unwrap();
        let second = unsafe { HeldResource::<Memory>::claim(&KEY, || -> Result<Memory, ()> { panic!("второй владелец не должен получить доступ") }) };
        assert!(second.is_err());
        release_send.send(()).unwrap();
        first.join().unwrap();
    });
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn failed_factory_allows_a_new_owner_after_cleanup() {
    static KEY: ResourceKey = ResourceKey::new();
    let first = unsafe { HeldResource::<Memory>::claim(&KEY, || Err::<Memory, _>("ошибка выделения")) };
    assert!(matches!(first, Err(resource::CreateError::Prepare("ошибка выделения"))));
    let second = unsafe { HeldResource::claim(&KEY, || Ok::<_, ()>(Memory(Arc::new(AtomicUsize::new(0))))) };
    let mut second = second.unwrap();
    unsafe { second.owner().abort_unexposed() }.unwrap();
}
