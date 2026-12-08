//! Check address calculation and ownership of the CMA without core and iron.
extern crate self as kernel;

use core::ffi::{c_char, c_void};
use core::sync::atomic::{AtomicUsize, Ordering};

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static RELEASES: AtomicUsize = AtomicUsize::new(0);
static ALLOC_PAGES: AtomicUsize = AtomicUsize::new(0);
static MAP_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static UNMAPS: AtomicUsize = AtomicUsize::new(0);
static DEVICE_PUTS: AtomicUsize = AtomicUsize::new(0);

#[macro_export]
macro_rules! pr_warn { ($($arg:tt)*) => {{ let _ = format_args!($($arg)*); }} }

pub mod prelude {
    pub use crate::pr_warn;
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct Error(pub i32);
    impl Error {
        pub fn from_errno(value: i32) -> Self {
            Self(value)
        }
    }
    pub type Result<T> = core::result::Result<T, Error>;
    pub const EINVAL: Error = Error(-22);
    pub const ENODEV: Error = Error(-19);
    pub const ENOMEM: Error = Error(-12);
    pub const EFAULT: Error = Error(-14);
    pub const ENOTSUPP: Error = Error(-524);
}

pub mod device {
    pub struct Core;
}
pub mod platform {
    #[repr(transparent)]
    pub struct Device<T>(
        pub crate::bindings::platform_device,
        pub core::marker::PhantomData<T>,
    );
}
#[allow(non_camel_case_types)]
pub mod bindings {
    use core::ffi::c_void;
    #[repr(C)]
    pub struct device {
        pub of_node: *mut c_void,
    }
    #[repr(C)]
    pub struct platform_device {
        pub dev: device,
    }
    #[repr(C)]
    pub struct of_phandle_args {
        pub np: *mut c_void,
        pub count: i32,
        pub args: [u32; 16],
    }
    pub unsafe fn kmap_local_page(_: *mut c_void) -> *mut c_void {
        core::ptr::null_mut()
    }
    pub unsafe fn kunmap_local(_: *mut c_void) {}
}

#[unsafe(no_mangle)]
extern "C" fn cma_alloc(_: *mut c_void, count: usize, _: u32, _: bool) -> *mut c_void {
    ALLOC_PAGES.store(count, Ordering::SeqCst);
    0x1000usize as *mut c_void
}
#[unsafe(no_mangle)]
extern "C" fn cma_release(_: *mut c_void, _: *const c_void, _: usize) -> bool {
    RELEASES.fetch_add(1, Ordering::SeqCst);
    true
}
#[unsafe(no_mangle)]
extern "C" fn get_device(device: *mut c_void) -> *mut c_void {
    device
}
#[unsafe(no_mangle)]
extern "C" fn put_device(_: *mut c_void) {
    DEVICE_PUTS.fetch_add(1, Ordering::SeqCst);
}
#[unsafe(no_mangle)]
extern "C" fn dma_map_page_attrs(
    _: *mut bindings::device,
    _: *mut c_void,
    _: usize,
    _: usize,
    _: i32,
    _: usize,
) -> u64 {
    MAP_ADDRESS.load(Ordering::SeqCst) as u64
}
#[unsafe(no_mangle)]
extern "C" fn dma_unmap_page_attrs(_: *mut bindings::device, _: u64, _: usize, _: i32, _: usize) {
    UNMAPS.fetch_add(1, Ordering::SeqCst);
}
#[unsafe(no_mangle)]
static memstart_addr: i64 = 0;
#[unsafe(no_mangle)]
extern "C" fn __of_parse_phandle_with_args(
    _: *const c_void,
    _: *const c_char,
    _: *const c_char,
    _: i32,
    _: i32,
    _: *mut c_void,
) -> i32 {
    -1
}
#[unsafe(no_mangle)]
extern "C" fn of_device_is_available(_: *const c_void) -> bool {
    false
}
#[unsafe(no_mangle)]
extern "C" fn of_device_is_compatible(_: *const c_void, _: *const c_char) -> i32 {
    0
}
#[unsafe(no_mangle)]
extern "C" fn of_property_read_bool(_: *const c_void, _: *const c_char) -> bool {
    false
}
#[unsafe(no_mangle)]
extern "C" fn of_reserved_mem_lookup(_: *const c_void) -> *mut c_void {
    core::ptr::null_mut()
}
#[unsafe(no_mangle)]
extern "C" fn of_node_put(_: *mut c_void) {}

#[allow(dead_code)]
#[path = "image.rs"]
pub mod image;
#[allow(dead_code)]
mod cma;
