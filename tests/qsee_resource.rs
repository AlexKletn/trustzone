#[path = "../src/qsee/resource/mod.rs"]
mod resource;

use resource::{Error, ResourceKey, ResourceOwner, Stage};

#[test]
fn ownership_is_unique_and_unbind_waits_for_proven_cleanup() {
    let key = ResourceKey::new();
    let mut owner = unsafe { ResourceOwner::claim(&key) }.unwrap();
    assert!(matches!(unsafe { ResourceOwner::claim(&key) }, Err(Error::AlreadyClaimed)));
    assert!(!owner.may_unbind());
    owner.begin_registration().unwrap();
    unsafe { owner.registration_confirmed() }.unwrap();
    let call = owner.admit().unwrap();
    owner.begin_drain().unwrap();
    assert!(matches!(owner.admit(), Err(Error::WrongStage)));
    assert_eq!(unsafe { owner.begin_deletion() }, Err(Error::CallsInFlight));
    unsafe { owner.finish(call) }.unwrap();
    unsafe { owner.begin_deletion() }.unwrap();
    assert!(!owner.may_unbind());
    unsafe { owner.deletion_confirmed() }.unwrap();
    assert_eq!(owner.stage(), Stage::Released);
    assert!(owner.may_unbind());
    assert!(matches!(unsafe { ResourceOwner::claim(&key) }, Err(Error::AlreadyClaimed)));
    drop(owner);
    assert!(unsafe { ResourceOwner::claim(&key) }.is_ok());
}

#[test]
fn lost_bridge_result_is_permanently_fenced() {
    let key = ResourceKey::new();
    let mut owner = unsafe { ResourceOwner::claim(&key) }.unwrap();
    owner.begin_registration().unwrap();
    owner.mark_uncertain().unwrap();
    assert_eq!(owner.stage(), Stage::Fenced);
    assert!(owner.begin_registration().is_err());
    assert!(unsafe { owner.registration_confirmed() }.is_err());
    assert!(!owner.may_unbind());
    drop(owner);
    assert!(matches!(unsafe { ResourceOwner::claim(&key) }, Err(Error::AlreadyClaimed)));
}

#[test]
fn a_foreign_call_never_unblocks_the_original_pool() {
    let first_key = ResourceKey::new();
    let second_key = ResourceKey::new();
    let mut first = unsafe { ResourceOwner::claim(&first_key) }.unwrap();
    let mut second = unsafe { ResourceOwner::claim(&second_key) }.unwrap();
    for owner in [&mut first, &mut second] {
        owner.begin_registration().unwrap();
        unsafe { owner.registration_confirmed() }.unwrap();
    }
    let call = first.admit().unwrap();
    let (_, call) = unsafe { second.finish(call) }.unwrap_err();
    first.begin_drain().unwrap();
    assert_eq!(unsafe { first.begin_deletion() }, Err(Error::CallsInFlight));
    unsafe { first.finish(call) }.unwrap();
    unsafe { first.begin_deletion() }.unwrap();
}

#[test]
fn failure_before_exposure_allows_reclaim_after_owner_drop() {
    let key = ResourceKey::new();
    let mut owner = unsafe { ResourceOwner::claim(&key) }.unwrap();
    unsafe { owner.abort_unexposed() }.unwrap();
    assert!(owner.may_unbind());
    assert_eq!(owner.begin_registration(), Err(Error::WrongStage));
    assert!(matches!(unsafe { ResourceOwner::claim(&key) }, Err(Error::AlreadyClaimed)));
    drop(owner);
    assert!(unsafe { ResourceOwner::claim(&key) }.is_ok());
}

#[test]
fn lost_deletion_response_cannot_authorize_unbind() {
    let key = ResourceKey::new();
    let mut owner = unsafe { ResourceOwner::claim(&key) }.unwrap();
    owner.begin_registration().unwrap();
    unsafe { owner.registration_confirmed() }.unwrap();
    owner.begin_drain().unwrap();
    unsafe { owner.begin_deletion() }.unwrap();
    owner.mark_uncertain().unwrap();
    assert!(!owner.may_unbind());
    assert_eq!(unsafe { owner.deletion_confirmed() }, Err(Error::WrongStage));
}

#[test]
fn parallel_claims_for_one_key_have_one_owner() {
    let key = ResourceKey::new();
    let successful = std::thread::scope(|scope| {
        let tasks: Vec<_> = (0..16).map(|_| scope.spawn(|| unsafe { ResourceOwner::claim(&key) }.is_ok())).collect();
        tasks.into_iter().map(|task| task.join().unwrap()).filter(|won| *won).count()
    });
    assert_eq!(successful, 1);
}

#[test]
fn racing_unbind_and_calls_share_the_resource_owner() {
    use std::sync::{Arc, Barrier, Mutex, atomic::{AtomicUsize, Ordering}};
    let key = &*Box::leak(Box::new(ResourceKey::new()));
    let mut initial = unsafe { ResourceOwner::claim(key) }.unwrap();
    initial.begin_registration().unwrap();
    unsafe { initial.registration_confirmed() }.unwrap();
    let owner = Arc::new(Mutex::new(initial));
    let start = Arc::new(Barrier::new(17));
    let admitted = Arc::new(Barrier::new(17));
    let finish = Arc::new(Barrier::new(17));
    let count = Arc::new(AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for _ in 0..16 {
            let (owner, start, admitted, finish, count) = (owner.clone(), start.clone(), admitted.clone(), finish.clone(), count.clone());
            scope.spawn(move || {
                start.wait();
                let call = owner.lock().unwrap().admit().ok();
                if call.is_some() { count.fetch_add(1, Ordering::SeqCst); }
                admitted.wait();
                finish.wait();
                if let Some(call) = call { unsafe { owner.lock().unwrap().finish(call) }.unwrap(); }
            });
        }
        start.wait();
        owner.lock().unwrap().begin_drain().unwrap();
        admitted.wait();
        let mut guard = owner.lock().unwrap();
        assert!(matches!(guard.admit(), Err(Error::WrongStage)));
        if count.load(Ordering::SeqCst) != 0 {
            assert_eq!(unsafe { guard.begin_deletion() }, Err(Error::CallsInFlight));
        }
        drop(guard);
        finish.wait();
    });
    unsafe { owner.lock().unwrap().begin_deletion() }.unwrap();
}

#[test]
fn losing_a_call_during_detach_keeps_pool_fenced() {
    let key = ResourceKey::new();
    let mut owner = unsafe { ResourceOwner::claim(&key) }.unwrap();
    owner.begin_registration().unwrap();
    unsafe { owner.registration_confirmed() }.unwrap();
    let lost = owner.admit().unwrap();
    owner.begin_drain().unwrap();
    drop(lost);
    assert_eq!(unsafe { owner.begin_deletion() }, Err(Error::CallsInFlight));
    assert!(!owner.may_unbind());
}
