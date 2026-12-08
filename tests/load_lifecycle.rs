#[allow(dead_code)]
#[path = "../kernel/shared/application_owner.rs"] mod core;
#[allow(dead_code)]
#[path = "../kernel/shared/application_sessions.rs"] mod sessions;
#[allow(dead_code, unused_imports)]
#[path = "../kernel/shared/dispatch/mod.rs"] mod dispatch;
#[allow(dead_code, unused_imports)]
#[path = "../src/lifecycle/mod.rs"] mod lifecycle;

use core::{ApplicationId, ApplicationKind, OwnerKey};
use lifecycle::{LoadBook, LoadError, LoadKey, ModuleLease, Registry};
use std::{num::NonZeroU32, sync::{Arc, atomic::{AtomicUsize, Ordering}}};

#[derive(Debug)]
struct Lease(Arc<AtomicUsize>);
unsafe impl ModuleLease for Lease {}
impl Drop for Lease { fn drop(&mut self) { self.0.fetch_sub(1, Ordering::SeqCst); } }

#[derive(Debug)]
struct Image(Arc<AtomicUsize>);
unsafe impl dispatch::RetainedBuffers for Image {}
impl Drop for Image { fn drop(&mut self) { self.0.fetch_add(1, Ordering::SeqCst); } }

fn id(value: u32) -> ApplicationId { ApplicationId(NonZeroU32::new(value).unwrap()) }

#[test]
fn unknown_submission_keeps_image_and_pin_and_blocks_same_name() {
    let key = LoadKey::new();
    let mut loads = unsafe { LoadBook::<1>::claim(&key) }.unwrap();
    let pins = Arc::new(AtomicUsize::new(1));
    let drops = Arc::new(AtomicUsize::new(0));
    let source = Vec::from(&b"test-ta"[..]);
    let kind = ApplicationKind::from_bytes(&source).unwrap();
    drop(source);
    let ticket = loads.begin(kind, Image(drops.clone()), Lease(pins.clone())).unwrap();
    let ticket = loads.submit(ticket).unwrap();
    let unknown = loads.unknown(ticket).unwrap();
    drop(unknown);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    pins.fetch_add(1, Ordering::SeqCst);
    let retry_kind = ApplicationKind::from_bytes(b"test-ta").unwrap();
    let error = loads.begin(retry_kind, Image(drops.clone()), Lease(pins.clone())).unwrap_err();
    assert_eq!(error.0, LoadError::Duplicate);
    drop(error);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
}

#[test]
fn successful_load_keeps_pin_until_verified_release() {
    let key = LoadKey::new();
    let owners = [OwnerKey::new()];
    let mut loads = unsafe { LoadBook::<1>::claim(&key) }.unwrap();
    let mut applications = Registry::<1, 1>::new(&owners);
    let pins = Arc::new(AtomicUsize::new(1));
    let drops = Arc::new(AtomicUsize::new(0));
    let ticket = loads.begin(ApplicationKind::named("test-ta"), Image(drops.clone()), Lease(pins.clone())).unwrap();
    let ticket = loads.submit(ticket).unwrap();
    let resident = unsafe { loads.complete(&mut applications, ticket, id(7)) }.unwrap();
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    applications.fence(resident.application()).unwrap();
    applications.revoke(resident.application()).unwrap();
    let released = unsafe { loads.release(&mut applications, resident) }.unwrap();
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    drop(released);
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn pre_submit_abort_returns_resources_without_poisoning_name() {
    let key = LoadKey::new();
    let mut loads = unsafe { LoadBook::<1>::claim(&key) }.unwrap();
    let pins = Arc::new(AtomicUsize::new(1));
    let drops = Arc::new(AtomicUsize::new(0));
    let kind = ApplicationKind::named("test-ta");
    let ticket = loads.begin(kind, Image(drops.clone()), Lease(pins.clone())).unwrap();
    let released = unsafe { loads.abort_unsubmitted(ticket) }.unwrap();
    drop(released);
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    pins.fetch_add(1, Ordering::SeqCst);
    let ticket = loads.begin(kind, Image(drops.clone()), Lease(pins.clone())).unwrap();
    drop(unsafe { loads.abort_unsubmitted(ticket) }.unwrap());
}

#[test]
fn publication_failure_after_success_is_unknown_and_blocks_retry() {
    let key = LoadKey::new();
    let owners = [OwnerKey::new()];
    let mut loads = unsafe { LoadBook::<1>::claim(&key) }.unwrap();
    let mut applications = Registry::<1, 1>::new(&owners);
    unsafe { applications.publish(ApplicationKind::named("other"), id(7)) }.unwrap();
    let pins = Arc::new(AtomicUsize::new(1));
    let drops = Arc::new(AtomicUsize::new(0));
    let kind = ApplicationKind::named("test-ta");
    let ticket = loads.begin(kind, Image(drops.clone()), Lease(pins.clone())).unwrap();
    let ticket = loads.submit(ticket).unwrap();
    let (error, uncertain) = unsafe { loads.complete(&mut applications, ticket, id(7)) }.unwrap_err();
    assert!(matches!(error, LoadError::Publication(_)));
    drop(uncertain);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    pins.fetch_add(1, Ordering::SeqCst);
    let error = loads.begin(kind, Image(drops.clone()), Lease(pins.clone())).unwrap_err();
    assert_eq!(error.0, LoadError::Duplicate);
}

#[test]
fn release_refuses_until_ta_is_revoked_and_keeps_resident() {
    let key = LoadKey::new();
    let owners = [OwnerKey::new()];
    let mut loads = unsafe { LoadBook::<1>::claim(&key) }.unwrap();
    let mut applications = Registry::<1, 1>::new(&owners);
    let pins = Arc::new(AtomicUsize::new(1));
    let drops = Arc::new(AtomicUsize::new(0));
    let ticket = loads.begin(ApplicationKind::named("test-ta"), Image(drops.clone()), Lease(pins.clone())).unwrap();
    let ticket = loads.submit(ticket).unwrap();
    let resident = unsafe { loads.complete(&mut applications, ticket, id(7)) }.unwrap();
    let (_, resident) = unsafe { loads.release(&mut applications, resident) }.unwrap_err();
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    applications.fence(resident.application()).unwrap();
    applications.revoke(resident.application()).unwrap();
    drop(unsafe { loads.release(&mut applications, resident) }.unwrap());
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn rejected_before_dispatch_returns_image_and_allows_retry() {
    let key = LoadKey::new();
    let mut loads = unsafe { LoadBook::<1>::claim(&key) }.unwrap();
    let pins = Arc::new(AtomicUsize::new(1));
    let drops = Arc::new(AtomicUsize::new(0));
    let kind = ApplicationKind::named("test-ta");
    let ticket = loads.begin(kind, Image(drops.clone()), Lease(pins.clone())).unwrap();
    let submitted = loads.submit(ticket).unwrap();
    drop(unsafe { loads.abort_not_dispatched(submitted) }.unwrap());
    assert_eq!(pins.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    pins.fetch_add(1, Ordering::SeqCst);
    let retry = loads.begin(kind, Image(drops.clone()), Lease(pins.clone())).unwrap();
    drop(unsafe { loads.abort_unsubmitted(retry) }.unwrap());
}

#[test]
fn released_image_is_destroyed_before_the_module_pin() {
    #[derive(Debug)]
    struct OrderedImage(Arc<std::sync::Mutex<Vec<&'static str>>>);
    unsafe impl dispatch::RetainedBuffers for OrderedImage {}
    impl Drop for OrderedImage { fn drop(&mut self) { self.0.lock().unwrap().push("image"); } }
    #[derive(Debug)]
    struct OrderedLease(Arc<std::sync::Mutex<Vec<&'static str>>>);
    unsafe impl ModuleLease for OrderedLease {}
    impl Drop for OrderedLease { fn drop(&mut self) { self.0.lock().unwrap().push("pin"); } }
    let order = Arc::new(std::sync::Mutex::new(Vec::new()));
    let key = LoadKey::new();
    let mut loads = unsafe { LoadBook::<1>::claim(&key) }.unwrap();
    let ticket = loads.begin(ApplicationKind::named("test-ta"), OrderedImage(order.clone()), OrderedLease(order.clone())).unwrap();
    drop(unsafe { loads.abort_unsubmitted(ticket) }.unwrap());
    assert_eq!(*order.lock().unwrap(), ["image", "pin"]);
}

#[test]
fn failed_image_cleanup_keeps_module_pinned() {
    #[derive(Debug)]
    struct BrokenImage;
    unsafe impl dispatch::RetainedBuffers for BrokenImage {}
    impl Drop for BrokenImage { fn drop(&mut self) { panic!("сбой очистки образа"); } }
    let key = LoadKey::new();
    let mut loads = unsafe { LoadBook::<1>::claim(&key) }.unwrap();
    let pins = Arc::new(AtomicUsize::new(1));
    let ticket = loads.begin(ApplicationKind::named("test-ta"), BrokenImage, Lease(pins.clone())).unwrap();
    let released = unsafe { loads.abort_unsubmitted(ticket) }.unwrap();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(released))).is_err());
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    pins.fetch_add(1, Ordering::SeqCst);
    let refused = loads.begin(ApplicationKind::named("test-ta"), BrokenImage, Lease(pins.clone()));
    assert!(matches!(&refused, Err((LoadError::Duplicate, _, _))));
    let (_, image, lease) = refused.unwrap_err();
    std::mem::forget(image);
    drop(lease);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
}
