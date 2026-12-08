#[allow(dead_code)]
#[path = "../kernel/shared/application_owner.rs"]
mod core;
#[allow(dead_code)]
#[path = "../kernel/shared/application_sessions.rs"]
mod sessions;
#[allow(dead_code, unused_imports)]
#[path = "../kernel/shared/dispatch/mod.rs"]
mod dispatch;
#[path = "../src/lifecycle/mod.rs"]
mod lifecycle;

use core::{ApplicationId, ApplicationKind, OwnerKey};
use lifecycle::{FileContext, ModuleLease, Registry};
use std::{num::NonZeroU32, sync::{Arc, atomic::{AtomicUsize, Ordering}}};

#[derive(Debug)]
struct Lease(Arc<AtomicUsize>);
unsafe impl ModuleLease for Lease {}
impl Drop for Lease {
    fn drop(&mut self) { self.0.fetch_sub(1, Ordering::SeqCst); }
}

struct Buffers(Arc<AtomicUsize>);
unsafe impl dispatch::RetainedBuffers for Buffers {}
impl Drop for Buffers {
    fn drop(&mut self) { self.0.fetch_add(1, Ordering::SeqCst); }
}

#[test]
fn unknown_result_and_dropped_record_keep_the_module_and_buffers() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let app = unsafe { registry.publish(ApplicationKind::named("ta"), ApplicationId(NonZeroU32::new(1).unwrap())) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let pins = Arc::new(AtomicUsize::new(1));
    let releases = Arc::new(AtomicUsize::new(0));
    let call = registry.admit_pinned(&session, Lease(pins.clone())).unwrap();
    let pending = unsafe { registry.unknown_pinned(call, Buffers(releases.clone())) };
    assert!(pending.fence_error().is_none());
    drop(pending);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(releases.load(Ordering::SeqCst), 0);
    assert!(registry.revoke(&app).is_err());
}

#[test]
fn confirmed_completion_releases_pin_but_interruption_does_not() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let app = unsafe { registry.publish(ApplicationKind::named("ta"), ApplicationId(NonZeroU32::new(1).unwrap())) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let pins = Arc::new(AtomicUsize::new(1));
    let call = registry.admit_pinned(&session, Lease(pins.clone())).unwrap();
    unsafe { registry.finish_pinned(call) }.unwrap();
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    pins.store(1, Ordering::SeqCst);
    let interrupted = registry.admit_pinned(&session, Lease(pins.clone())).unwrap();
    drop(interrupted);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    registry.fence(&app).unwrap();
    assert!(registry.revoke(&app).is_err());
}

#[test]
fn rejected_unbound_file_releases_pin_before_any_dispatch() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let file = FileContext::new();
    let pins = Arc::new(AtomicUsize::new(1));
    assert!(file.admit_pinned(&mut registry, Lease(pins.clone())).is_err());
    assert_eq!(pins.load(Ordering::SeqCst), 0);
}

#[test]
fn wrong_registry_cannot_release_pin_for_an_unfinished_call() {
    let keys = [OwnerKey::new()];
    let other_keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let mut other = Registry::<1, 1>::new(&other_keys);
    let app = unsafe { registry.publish(ApplicationKind::named("ta"), ApplicationId(NonZeroU32::new(1).unwrap())) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let pins = Arc::new(AtomicUsize::new(1));
    let call = registry.admit_pinned(&session, Lease(pins.clone())).unwrap();
    let (_, call) = unsafe { other.finish_pinned(call) }.unwrap_err();
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    unsafe { registry.finish_pinned(call) }.unwrap();
    assert_eq!(pins.load(Ordering::SeqCst), 0);
}
