// SPDX-License-Identifier: GPL-2.0
//! Checking the preservation of the CMA image with an indefinite response of the bridge.
#![allow(dead_code, non_camel_case_types)]
extern crate self as kernel;

pub mod prelude {
    #[derive(Debug, PartialEq, Eq)]
    pub struct Error(pub i32);
    impl Error { pub fn from_errno(value: i32) -> Self { Self(value) } }
    pub const EBUSY: Error = Error(-16);
    pub const EINVAL: Error = Error(-22);
    pub type Result<T> = core::result::Result<T, Error>;
}
pub mod bindings { pub struct device; }
mod image { pub struct ImageLengths; }

mod cma {
    use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use crate::{bindings, prelude::*, image::ImageLengths};
    use core::ptr::NonNull;
    pub static ADDRESS: AtomicU64 = AtomicU64::new(0x1000);
    pub static RELEASES: AtomicUsize = AtomicUsize::new(0);
    pub struct ImagePool;
    pub enum PrepareError { Memory(Error), Image(()) }
    pub struct CmaImage;
    impl Drop for CmaImage { fn drop(&mut self) { RELEASES.fetch_add(1, Ordering::SeqCst); } }
    pub struct MappedImage(CmaImage);
    impl ImagePool {
        pub unsafe fn prepare_exclusive_image(&self, _: &(), _: &[Option<&[u8]>]) -> core::result::Result<CmaImage, PrepareError> { Ok(CmaImage) }
    }
    impl CmaImage {
        pub unsafe fn map_for_device(self, _: NonNull<bindings::device>) -> core::result::Result<MappedImage, (Error, Self)> { Ok(MappedImage(self)) }
    }
    impl MappedImage {
        pub fn physical_address(&self) -> u64 { ADDRESS.load(Ordering::SeqCst) }
        pub fn allocation_size(&self) -> usize { 4096 }
        pub fn lengths(&self) -> ImageLengths { ImageLengths }
        pub unsafe fn finish(self) -> CmaImage { self.0 }
    }
}
mod firmware {
    use crate::{bindings, prelude::*};
    pub unsafe fn with_image<T>(_: *mut bindings::device, _: &impl crate::firmware_source::FirmwareSource, f: impl FnOnce(&(), &[Option<&[u8]>], ()) -> Result<T>) -> Result<T> { f(&(), &[], ()) }
}
#[path = "firmware_source.rs"]
mod firmware_source;
#[path = "image_gate.rs"]
mod image_gate;
#[allow(dead_code)]
#[path = "bridge.rs"]
mod bridge;
#[path = "image_owner.rs"]
mod image_owner;

use core::sync::atomic::{AtomicUsize, Ordering};
static CALLS: AtomicUsize = AtomicUsize::new(0);
static GATE: image_gate::ImageGate = image_gate::ImageGate::new();

struct TestFirmware;

impl firmware_source::FirmwareSource for TestFirmware {
    fn metadata(&self) -> &core::ffi::CStr { c"test.mdt" }
    fn segment(&self, _: usize, _: &mut [u8; 64]) -> prelude::Result<()> { Ok(()) }
    fn image_limit(&self) -> usize { 4096 }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn qcom_scm_shm_bridge_create(_: u64, _: u64, _: u64, _: u64, _: *mut u64) -> i32 {
    CALLS.fetch_add(1, Ordering::SeqCst);
    -5
}

#[test]
fn failure_before_bridge_releases_and_unknown_bridge_retains() {
    let device = core::ptr::NonNull::dangling();
    let pool = cma::ImagePool;
    cma::ADDRESS.store(1, Ordering::SeqCst);
    assert!(unsafe { image_owner::prepare(&GATE, device, device, &pool, &TestFirmware) }.is_err());
    assert_eq!(cma::RELEASES.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
    cma::ADDRESS.store(0x1000, Ordering::SeqCst);
    assert!(unsafe { image_owner::prepare(&GATE, device, device, &pool, &TestFirmware) }.is_err());
    assert_eq!(cma::RELEASES.load(Ordering::SeqCst), 1);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
    assert!(unsafe { image_owner::prepare(&GATE, device, device, &pool, &TestFirmware) }.is_err());
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}
