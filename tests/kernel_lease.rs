#[path = "../src/lifecycle/module_lease.rs"]
mod module_lease;
use module_lease::ModuleLease;
#[path = "../src/lifecycle/kernel_lease.rs"]
mod kernel_lease;

use core::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct ThisModule;
impl ThisModule {
    fn as_ptr(&self) -> *mut c_void { core::ptr::dangling_mut() }
}
static THIS_MODULE: ThisModule = ThisModule;
static ALLOW: AtomicBool = AtomicBool::new(false);
static GETS: AtomicUsize = AtomicUsize::new(0);
static PUTS: AtomicUsize = AtomicUsize::new(0);

#[unsafe(no_mangle)]
unsafe extern "C" fn try_module_get(_: *mut c_void) -> bool {
    GETS.fetch_add(1, Ordering::SeqCst);
    ALLOW.load(Ordering::SeqCst)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn module_put(_: *mut c_void) {
    PUTS.fetch_add(1, Ordering::SeqCst);
}

#[test]
fn failed_get_never_puts_and_success_is_paired_once() {
    assert!(unsafe { kernel_lease::KernelLease::acquire() }.is_none());
    assert_eq!(PUTS.load(Ordering::SeqCst), 0);
    ALLOW.store(true, Ordering::SeqCst);
    let lease = unsafe { kernel_lease::KernelLease::acquire() }.unwrap();
    assert_eq!(PUTS.load(Ordering::SeqCst), 0);
    drop(lease);
    assert_eq!(GETS.load(Ordering::SeqCst), 2);
    assert_eq!(PUTS.load(Ordering::SeqCst), 1);
}
