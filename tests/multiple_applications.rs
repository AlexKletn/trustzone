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
#[path = "../src/contract/mod.rs"]
mod contract;
#[path = "../src/session_admission.rs"]
mod session_admission;
#[path = "../src/session_admission_error.rs"]
mod session_admission_error;

use core::{ApplicationId, ApplicationKind, OwnerKey};
use lifecycle::{Error, FileContext, Registry};
use std::{num::NonZeroU32, sync::{Arc, atomic::{AtomicUsize, Ordering}}};

fn id(value: u32) -> ApplicationId { ApplicationId(NonZeroU32::new(value).unwrap()) }

#[test]
fn logical_session_requires_permission_before_binding() {
    use contract::{ApplicationBinding, ApplicationCatalog, ApplicationId};
    use session_admission_error::SessionAdmissionError;

    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let application = unsafe {
        registry.publish(ApplicationKind::named("service"), self::id(1))
    }.unwrap();
    let id = ApplicationId::new([1; 16]).unwrap();
    let bindings = [ApplicationBinding { id, target: application }];
    let catalog = ApplicationCatalog::new(&bindings).unwrap();
    let mut file = FileContext::new();

    let denied = unsafe { session_admission::open(id, &catalog, &mut file, &mut registry, |_, _| false) };
    assert!(matches!(denied, Err(SessionAdmissionError::AccessDenied)));
    assert!(matches!(file.admit(&mut registry), Err(Error::UnboundFile)));

    unsafe { session_admission::open(id, &catalog, &mut file, &mut registry, |_, _| true) }.unwrap();
    let call = file.admit(&mut registry).unwrap();
    unsafe { registry.finish(call) }.unwrap();
    file.close(&mut registry).unwrap();
}

struct Resources(Arc<AtomicUsize>);
impl Drop for Resources {
    fn drop(&mut self) { self.0.fetch_add(1, Ordering::SeqCst); }
}
unsafe impl dispatch::RetainedBuffers for Resources {}

#[test]
fn unknown_call_fences_one_application_without_blocking_another() {
    let keys = [OwnerKey::new(), OwnerKey::new()];
    let mut registry = Registry::<2, 2>::new(&keys);
    let first = unsafe { registry.publish(ApplicationKind::named("service-a"), id(1)) }.unwrap();
    let second = unsafe { registry.publish(ApplicationKind::named("service-b"), id(2)) }.unwrap();
    let first_session = registry.open(&first).unwrap();
    let second_session = registry.open(&second).unwrap();
    unsafe { registry.authorize(&first_session) }.unwrap();
    unsafe { registry.authorize(&second_session) }.unwrap();
    let call = registry.admit(&first_session).unwrap();
    let releases = Arc::new(AtomicUsize::new(0));
    let pending = unsafe { registry.unknown(call, Resources(releases.clone())) };
    assert!(pending.fence_error().is_none());
    assert!(registry.admit(&first_session).is_err());
    assert!(registry.revoke(&first).is_err());
    let other = registry.admit(&second_session).unwrap();
    unsafe { registry.finish(other) }.unwrap();
    drop(pending);
    assert_eq!(releases.load(Ordering::SeqCst), 0);
    assert!(registry.revoke(&first).is_err());
}

#[test]
fn distinct_owners_and_stale_generations_do_not_cross_authorize() {
    let keys = [OwnerKey::new(), OwnerKey::new()];
    let other_keys = [OwnerKey::new(), OwnerKey::new()];
    let mut first = Registry::<2, 2>::new(&keys);
    let mut second = Registry::<2, 2>::new(&other_keys);
    let app = unsafe { first.publish(ApplicationKind::named("example"), id(7)) }.unwrap();
    let _other = unsafe { second.publish(ApplicationKind::named("example"), id(7)) }.unwrap();
    assert!(matches!(second.open(&app), Err(Error::ForeignApplication)));
    first.fence(&app).unwrap();
    first.revoke(&app).unwrap();
    unsafe { first.confirm_release(&app) }.unwrap();
    let new = unsafe { first.publish(ApplicationKind::named("example"), id(7)) }.unwrap();
    assert!(matches!(first.open(&app), Err(Error::StaleApplication)));
    assert!(first.open(&new).is_ok());
}

#[test]
fn duplicate_application_and_exhaustion_are_rejected() {
    let keys = [OwnerKey::new(), OwnerKey::new()];
    let mut registry = Registry::<2, 1>::new(&keys);
    let first = unsafe { registry.publish(ApplicationKind::named("service-a"), id(1)) }.unwrap();
    assert!(matches!(unsafe { registry.publish(ApplicationKind::named("service-a"), id(2)) }, Err(Error::DuplicateApplication)));
    assert!(matches!(unsafe { registry.publish(ApplicationKind::named("service-b"), id(1)) }, Err(Error::DuplicateApplication)));
    unsafe { registry.publish(ApplicationKind::named("service-b"), id(2)) }.unwrap();
    assert!(matches!(unsafe { registry.publish(ApplicationKind::named("service-c"), id(3)) }, Err(Error::Capacity)));
    let session = registry.open(&first).unwrap();
    assert!(registry.open(&first).is_err());
    registry.close(session).unwrap();
    assert!(registry.open(&first).is_ok());
}

#[test]
fn uncertain_teardown_never_reuses_application_identity() {
    let keys = [OwnerKey::new(), OwnerKey::new()];
    let mut registry = Registry::<2, 1>::new(&keys);
    let first = unsafe { registry.publish(ApplicationKind::named("service-a"), id(1)) }.unwrap();
    registry.fence(&first).unwrap();
    registry.revoke(&first).unwrap();
    registry.release_uncertain(&first).unwrap();
    assert!(matches!(unsafe { registry.confirm_release(&first) }, Err(Error::Session(_))));
    assert!(matches!(unsafe { registry.publish(ApplicationKind::named("service-a"), id(2)) }, Err(Error::DuplicateApplication)));
    assert!(matches!(unsafe { registry.publish(ApplicationKind::named("service-b"), id(1)) }, Err(Error::DuplicateApplication)));
    assert!(unsafe { registry.publish(ApplicationKind::named("service-b"), id(2)) }.is_ok());
}

#[test]
fn closing_file_with_outstanding_call_does_not_release_application() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let app = unsafe { registry.publish(ApplicationKind::named("service"), id(1)) }.unwrap();
    let first = registry.open(&app).unwrap();
    unsafe { registry.authorize(&first) }.unwrap();
    let call = registry.admit(&first).unwrap();
    registry.close(first).unwrap();
    let replacement = registry.open(&app).unwrap();
    assert!(registry.admit(&replacement).is_err());
    registry.fence(&app).unwrap();
    assert!(registry.revoke(&app).is_err());
    unsafe { registry.finish(call) }.unwrap();
    registry.revoke(&app).unwrap();
}

#[test]
fn two_unknown_calls_keep_their_resources_when_application_is_already_fenced() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let app = unsafe { registry.publish(ApplicationKind::named("service"), id(1)) }.unwrap();
    let session = registry.open(&app).unwrap();
    unsafe { registry.authorize(&session) }.unwrap();
    let first = registry.admit(&session).unwrap();
    let second = registry.admit(&session).unwrap();
    let releases = Arc::new(AtomicUsize::new(0));
    let first = unsafe { registry.unknown(first, Resources(releases.clone())) };
    let second = unsafe { registry.unknown(second, Resources(releases.clone())) };
    assert!(first.fence_error().is_none());
    assert!(second.fence_error().is_none());
    drop((first, second));
    assert_eq!(releases.load(Ordering::SeqCst), 0);
    assert!(registry.revoke(&app).is_err());
}

#[test]
fn file_can_open_before_ta_is_selected_but_cannot_invoke_without_binding() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let mut file = FileContext::new();
    assert!(matches!(file.admit(&mut registry), Err(Error::UnboundFile)));
    let app = unsafe { registry.publish(ApplicationKind::named("service"), id(1)) }.unwrap();
    unsafe { file.bind(&mut registry, &app) }.unwrap();
    let call = file.admit(&mut registry).unwrap();
    unsafe { registry.finish(call) }.unwrap();
    file.close(&mut registry).unwrap();
    assert!(matches!(file.admit(&mut registry), Err(Error::UnboundFile)));
}

#[test]
fn file_cannot_replace_an_existing_authorized_application() {
    let keys = [OwnerKey::new(), OwnerKey::new()];
    let mut registry = Registry::<2, 1>::new(&keys);
    let first = unsafe { registry.publish(ApplicationKind::named("first"), id(1)) }.unwrap();
    let second = unsafe { registry.publish(ApplicationKind::named("second"), id(2)) }.unwrap();
    let mut file = FileContext::new();
    unsafe { file.bind(&mut registry, &first) }.unwrap();
    assert!(matches!(unsafe { file.bind(&mut registry, &second) }, Err(Error::AlreadyBoundFile)));
    let call = file.admit(&mut registry).unwrap();
    unsafe { registry.finish(call) }.unwrap();
    file.close(&mut registry).unwrap();
    unsafe { file.bind(&mut registry, &second) }.unwrap();
    file.close(&mut registry).unwrap();
}

#[test]
fn failed_close_preserves_context_until_its_own_registry_closes_it() {
    let keys = [OwnerKey::new()];
    let other_keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let mut other = Registry::<1, 1>::new(&other_keys);
    let app = unsafe { registry.publish(ApplicationKind::named("first"), id(1)) }.unwrap();
    let mut file = FileContext::new();
    unsafe { file.bind(&mut registry, &app) }.unwrap();
    assert_eq!(file.close(&mut other), Err(Error::ForeignApplication));
    let call = file.admit(&mut registry).unwrap();
    unsafe { registry.finish(call) }.unwrap();
    file.close(&mut registry).unwrap();
    assert!(registry.open(&app).is_ok());
}

#[test]
fn closing_file_after_revoke_and_release_does_not_leak_context() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let app = unsafe { registry.publish(ApplicationKind::named("first"), id(1)) }.unwrap();
    let mut file = FileContext::new();
    unsafe { file.bind(&mut registry, &app) }.unwrap();
    registry.fence(&app).unwrap();
    registry.revoke(&app).unwrap();
    assert!(file.close(&mut registry).is_ok());
    unsafe { registry.confirm_release(&app) }.unwrap();
    let second = unsafe { registry.publish(ApplicationKind::named("second"), id(2)) }.unwrap();
    unsafe { file.bind(&mut registry, &second) }.unwrap();
    file.close(&mut registry).unwrap();
}

#[test]
fn closing_old_file_after_new_generation_preserves_new_context() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let old = unsafe { registry.publish(ApplicationKind::named("first"), id(1)) }.unwrap();
    let mut stale = FileContext::new();
    unsafe { stale.bind(&mut registry, &old) }.unwrap();
    registry.fence(&old).unwrap();
    registry.revoke(&old).unwrap();
    unsafe { registry.confirm_release(&old) }.unwrap();
    let new = unsafe { registry.publish(ApplicationKind::named("second"), id(2)) }.unwrap();
    let mut active = FileContext::new();
    unsafe { active.bind(&mut registry, &new) }.unwrap();
    stale.close(&mut registry).unwrap();
    let call = active.admit(&mut registry).unwrap();
    unsafe { registry.finish(call) }.unwrap();
    active.close(&mut registry).unwrap();
}

#[test]
fn closing_old_file_after_confirmed_release_before_republish_succeeds() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let old = unsafe { registry.publish(ApplicationKind::named("first"), id(1)) }.unwrap();
    let mut stale = FileContext::new();
    unsafe { stale.bind(&mut registry, &old) }.unwrap();
    registry.fence(&old).unwrap();
    registry.revoke(&old).unwrap();
    unsafe { registry.confirm_release(&old) }.unwrap();
    stale.close(&mut registry).unwrap();
    let new = unsafe { registry.publish(ApplicationKind::named("second"), id(2)) }.unwrap();
    unsafe { stale.bind(&mut registry, &new) }.unwrap();
    stale.close(&mut registry).unwrap();
}

#[test]
fn closing_file_after_uncertain_release_does_not_unfence_or_reuse_application() {
    let keys = [OwnerKey::new()];
    let mut registry = Registry::<1, 1>::new(&keys);
    let app = unsafe { registry.publish(ApplicationKind::named("first"), id(1)) }.unwrap();
    let mut file = FileContext::new();
    unsafe { file.bind(&mut registry, &app) }.unwrap();
    registry.fence(&app).unwrap();
    registry.revoke(&app).unwrap();
    registry.release_uncertain(&app).unwrap();
    file.close(&mut registry).unwrap();
    assert!(unsafe { registry.publish(ApplicationKind::named("first"), id(2)) }.is_err());
    assert!(unsafe { registry.confirm_release(&app) }.is_err());
}

#[test]
fn empty_registry_does_not_embed_every_application_context_array() {
    let size = std::mem::size_of::<Registry<'static, 64, 64>>();
    assert!(size < 4096, "реестр без загруженных TA занимает {size} байт");
}

#[test]
fn failed_slot_initialization_does_not_replace_existing_owner() {
    let keys = [OwnerKey::new()];
    let mut first = Registry::<1, 1>::new(&keys);
    let mut second = Registry::<1, 1>::new(&keys);
    let app = unsafe { first.publish(ApplicationKind::named("first"), id(1)) }.unwrap();
    assert!(unsafe { second.publish(ApplicationKind::named("second"), id(2)) }.is_err());
    let session = first.open(&app).unwrap();
    unsafe { first.authorize(&session) }.unwrap();
    let call = first.admit(&session).unwrap();
    unsafe { first.finish(call) }.unwrap();
    first.close(session).unwrap();
}

#[test]
fn owned_runtime_names_prevent_duplicates_and_allow_confirmed_republication() {
    let input = Vec::from(&b"dynamic-service"[..]);
    let kind = ApplicationKind::from_bytes(&input).unwrap();
    drop(input);
    let keys = [OwnerKey::new(), OwnerKey::new()];
    let mut registry = Registry::<2, 1>::new(&keys);
    let first = unsafe { registry.publish(kind, id(1)) }.unwrap();
    let same = ApplicationKind::from_bytes(b"dynamic-service").unwrap();
    assert!(matches!(unsafe { registry.publish(same, id(2)) }, Err(Error::DuplicateApplication)));
    registry.fence(&first).unwrap();
    registry.revoke(&first).unwrap();
    unsafe { registry.confirm_release(&first) }.unwrap();
    let second = unsafe { registry.publish(same, id(2)) }.unwrap();
    assert!(registry.open(&second).is_ok());
    assert!(matches!(registry.open(&first), Err(Error::StaleApplication)));
}
