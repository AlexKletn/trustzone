// SPDX-License-Identifier: GPL-2.0
//! Verification of both results and prohibition of re-deletion.
#[path = "bridge.rs"]
mod bridge;

use core::sync::atomic::{AtomicI32, AtomicU64, AtomicUsize, Ordering};
static TRANSPORT: AtomicI32 = AtomicI32::new(0);
static SECURE: AtomicU64 = AtomicU64::new(0);
static CALLS: AtomicUsize = AtomicUsize::new(0);

#[no_mangle]
unsafe extern "C" fn qcom_scm_shm_bridge_delete_result(_: u64, result: *mut u64) -> i32 {
    CALLS.fetch_add(1, Ordering::SeqCst);
    let status = TRANSPORT.load(Ordering::SeqCst);
    if status == 0 { unsafe { *result = SECURE.load(Ordering::SeqCst) }; }
    status
}

#[test]
fn delete_checks_full_secure_word_and_never_retries() {
    use bridge::{Bridge, Stage};
    let mut success = Bridge::registered(0);
    assert_eq!(success.stage(), Stage::Registered);
    assert_eq!(unsafe { success.delete_once() }, Stage::Deleted);
    assert_eq!(unsafe { success.delete_once() }, Stage::Deleted);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    SECURE.store(1u64 << 32, Ordering::SeqCst);
    let mut rejected = Bridge::registered(1);
    assert_eq!(unsafe { rejected.delete_once() }, Stage::DeleteRejected(1u64 << 32));
    assert_eq!(unsafe { rejected.delete_once() }, Stage::DeleteRejected(1u64 << 32));
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);

    TRANSPORT.store(-5, Ordering::SeqCst);
    SECURE.store(0, Ordering::SeqCst);
    let mut unknown = Bridge::registered(2);
    assert_eq!(unsafe { unknown.delete_once() }, Stage::DeleteUnknown);
    assert_eq!(unsafe { unknown.delete_once() }, Stage::DeleteUnknown);
    assert_eq!(CALLS.load(Ordering::SeqCst), 3);
}
