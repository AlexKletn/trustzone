extern crate self as kernel;

use core::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};

pub mod prelude {
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct Error(pub i32);
    impl Error { pub fn from_errno(value: i32) -> Self { Self(value) } }
    pub const ENODEV: Error = Error(-19);
    pub const EINVAL: Error = Error(-22);
    pub type Result<T> = core::result::Result<T, Error>;
}

pub mod bindings {
    use core::ffi::c_void;
    pub const PAGE_SIZE: u32 = 4096;
    #[repr(C)] pub struct device { pub of_node: *mut c_void }
    #[repr(C)] pub struct of_phandle_args { pub np: *mut c_void }
    #[repr(C)] pub struct resource { pub start: u64, pub end: u64 }
}

#[path = "../src/qsee/pool_region.rs"]
mod pool_region;
#[path = "../src/qsee/node.rs"]
mod node;
#[path = "../src/qsee/region_node.rs"]
mod region_node;

static MODE: AtomicUsize = AtomicUsize::new(0);
static PUTS: AtomicUsize = AtomicUsize::new(0);

#[unsafe(no_mangle)]
extern "C" fn __of_parse_phandle_with_args(_: *const c_void, _: *const c_char, _: *const c_char, _: i32, _: i32, out: *mut c_void) -> i32 {
    if MODE.load(Ordering::SeqCst) == 4 { return -2; }
    unsafe { (*out.cast::<bindings::of_phandle_args>()).np = core::ptr::dangling_mut::<c_void>() };
    0
}

#[unsafe(no_mangle)]
extern "C" fn of_device_is_available(node: *const c_void) -> bool {
    match MODE.load(Ordering::SeqCst) {
        1 => node == core::ptr::dangling::<u64>().cast(),
        5 => node != core::ptr::dangling::<u64>().cast(),
        _ => true,
    }
}
#[unsafe(no_mangle)]
extern "C" fn of_device_is_compatible(_: *const c_void, _: *const c_char) -> i32 { 1 }
#[unsafe(no_mangle)]
extern "C" fn of_property_read_bool(_: *const c_void, name: *const c_char) -> bool {
    let name = unsafe { core::ffi::CStr::from_ptr(name) };
    name == c"reusable" || (name == c"no-map" && MODE.load(Ordering::SeqCst) == 2)
}
#[unsafe(no_mangle)]
extern "C" fn of_reserved_mem_region_to_resource(_: *const c_void, _: i32, resource: *mut bindings::resource) -> i32 {
    unsafe {
        (*resource).start = 0x1000;
        (*resource).end = if MODE.load(Ordering::SeqCst) == 3 { 0x2ffe } else { 0x2fff };
    }
    0
}
#[unsafe(no_mangle)]
extern "C" fn of_node_put(_: *mut c_void) { PUTS.fetch_add(1, Ordering::SeqCst); }

#[test]
fn discovery_checks_region_and_releases_phandle_on_all_paths() {
    let mut device = bindings::device { of_node: core::ptr::dangling_mut::<u64>().cast() };
    for mode in 0..=5 {
        MODE.store(mode, Ordering::SeqCst);
        let before = PUTS.load(Ordering::SeqCst);
        let result = unsafe { region_node::inspect(&mut device) };
        if mode == 0 {
            let region = result.unwrap();
            assert_eq!((region.start(), region.length()), (0x1000, 0x2000));
            assert!(region.is_full_span(0x1000, 0x2000));
            assert!(!region.is_full_span(0x1000, 0x1000));
            assert!(!region.is_full_span(0x2000, 0x2000));
        } else {
            assert!(result.is_err());
        }
        assert_eq!(PUTS.load(Ordering::SeqCst) - before, usize::from(mode < 4));
    }
}
