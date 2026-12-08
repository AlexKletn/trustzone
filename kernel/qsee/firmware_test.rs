// SPDX-License-Identifier: GPL-2.0
//! Check the loader parts without a kernel and without a trusted environment.
extern crate self as kernel;

pub mod prelude {
    #[derive(Debug, PartialEq, Eq)]
    pub struct Error(pub i32);
    impl Error {
        pub fn from_errno(value: i32) -> Self {
            Self(value)
        }
    }
    pub const EIO: Error = Error(-5);
    pub const EINVAL: Error = Error(-22);
    pub const EFBIG: Error = Error(-27);
    pub const EBUSY: Error = Error(-16);
    pub type Result<T> = core::result::Result<T, Error>;
}

pub mod bindings {
    use std::{
        collections::BTreeMap,
        ffi::{c_char, CStr},
        sync::Mutex,
    };

    #[repr(C)]
    pub struct device {
        _private: u8,
    }
    #[repr(C)]
    pub struct firmware {
        pub size: usize,
        pub data: *const u8,
    }

    pub static FILES: Mutex<BTreeMap<String, Vec<u8>>> = Mutex::new(BTreeMap::new());
    pub static RELEASED: Mutex<usize> = Mutex::new(0);

    pub unsafe fn request_firmware_direct(
        out: *mut *const firmware,
        name: *const c_char,
        _: *mut device,
    ) -> i32 {
        let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap();
        let files = FILES.lock().unwrap();
        let Some(bytes) = files.get(name) else {
            return -2;
        };
        let data = Box::into_raw(bytes.clone().into_boxed_slice());
        let item = Box::new(firmware {
            size: bytes.len(),
            data: data.cast::<u8>(),
        });
        unsafe { *out = Box::into_raw(item) };
        0
    }

    pub unsafe fn release_firmware(value: *const firmware) {
        let item = unsafe { Box::from_raw(value.cast_mut()) };
        let slice = core::ptr::slice_from_raw_parts_mut(item.data.cast_mut(), item.size);
        drop(unsafe { Box::from_raw(slice) });
        *RELEASED.lock().unwrap() += 1;
    }
}

#[path = "image.rs"]
pub mod image;
#[path = "firmware.rs"]
mod qsee_firmware;
#[path = "firmware_source.rs"]
mod firmware_source;
#[path = "../../src/qsee/mod.rs"]
mod qsee;
#[path = "../../src/qsee/named_firmware.rs"]
mod named_firmware;
static FIRMWARE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn metadata() -> Vec<u8> {
    let mut bytes = vec![0; 176];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4..7].copy_from_slice(&[2, 1, 1]);
    bytes[32..40].copy_from_slice(&64u64.to_le_bytes());
    bytes[54..56].copy_from_slice(&56u16.to_le_bytes());
    bytes[56..58].copy_from_slice(&2u16.to_le_bytes());
    bytes[96..104].copy_from_slice(&3u64.to_le_bytes());
    bytes[152..160].copy_from_slice(&2u64.to_le_bytes());
    bytes
}

struct AlternateFirmware;

struct LimitedFirmware;

impl firmware_source::FirmwareSource for LimitedFirmware {
    fn metadata(&self) -> &core::ffi::CStr { c"other.mdt" }
    fn segment(&self, index: usize, name: &mut [u8; 64]) -> prelude::Result<()> {
        AlternateFirmware.segment(index, name)
    }
    fn image_limit(&self) -> usize { 180 }
}

impl firmware_source::FirmwareSource for AlternateFirmware {
    fn metadata(&self) -> &core::ffi::CStr { c"other.mdt" }
    fn segment(&self, index: usize, name: &mut [u8; 64]) -> prelude::Result<()> {
        let value = match index { 0 => b"other.b00\0", 1 => b"other.b01\0", _ => return Err(prelude::EINVAL) };
        name[..value.len()].copy_from_slice(value);
        Ok(())
    }
    fn image_limit(&self) -> usize { 181 }
}

#[test]
fn reads_names_and_limit_from_selected_source() {
    let _lock = FIRMWARE_TEST_LOCK.lock().unwrap();
    let mut files = bindings::FILES.lock().unwrap();
    files.insert("other.mdt".into(), metadata());
    files.insert("other.b00".into(), vec![1, 2, 3]);
    files.insert("other.b01".into(), vec![4, 5]);
    drop(files);
    let lengths = unsafe { qsee_firmware::inspect(core::ptr::null_mut(), &AlternateFirmware) }.unwrap();
    assert_eq!(lengths.image, 181);
}

#[test]
fn named_source_prepares_an_application_without_device_specific_names() {
    let _lock = FIRMWARE_TEST_LOCK.lock().unwrap();
    let mut files = bindings::FILES.lock().unwrap();
    files.insert("keymint.mdt".into(), metadata());
    files.insert("keymint.b00".into(), vec![1, 2, 3]);
    files.insert("keymint.b01".into(), vec![4, 5]);
    drop(files);
    let source = named_firmware::NamedFirmware::new(b"keymint", 181).unwrap();
    let lengths = unsafe { qsee_firmware::inspect(core::ptr::null_mut(), &source) }.unwrap();
    assert_eq!(lengths.image, 181);
    let limited = named_firmware::NamedFirmware::new(b"keymint", 180).unwrap();
    assert_eq!(unsafe { qsee_firmware::inspect(core::ptr::null_mut(), &limited) }, Err(prelude::EFBIG));
    assert!(named_firmware::NamedFirmware::new(b"../keymint", 181).is_none());
    assert!(named_firmware::NamedFirmware::new(b"keymint", 0).is_none());
}

#[test]
fn source_limit_prevents_delivery_and_releases_all_loaded_parts() {
    let _lock = FIRMWARE_TEST_LOCK.lock().unwrap();
    let mut files = bindings::FILES.lock().unwrap();
    files.insert("other.mdt".into(), metadata());
    files.insert("other.b00".into(), vec![1, 2, 3]);
    files.insert("other.b01".into(), vec![4, 5]);
    drop(files);
    *bindings::RELEASED.lock().unwrap() = 0;
    let result: prelude::Result<()> = unsafe {
        qsee_firmware::with_image(core::ptr::null_mut(), &LimitedFirmware, |_, _, _| {
            panic!("образ превышает предел источника")
        })
    };
    assert_eq!(result, Err(prelude::EFBIG));
    assert_eq!(*bindings::RELEASED.lock().unwrap(), 3);
    assert!(qsee_firmware::ReaderSlot::acquire().is_some());
}

#[test]
fn checks_all_segments_and_releases_every_firmware_on_success_or_error() {
    let _lock = FIRMWARE_TEST_LOCK.lock().unwrap();
    let mut files = bindings::FILES.lock().unwrap();
    files.insert("other.mdt".into(), metadata());
    files.insert("other.b00".into(), vec![1, 2, 3]);
    files.insert("other.b01".into(), vec![4, 5]);
    drop(files);
    *bindings::RELEASED.lock().unwrap() = 0;
    // SAFETY: The imitation does not address the device pointer.
    let image = unsafe { qsee_firmware::inspect(core::ptr::null_mut(), &AlternateFirmware) }.unwrap();
    assert_eq!(image.metadata, 176);
    assert_eq!(image.image, 181);
    assert_eq!(*bindings::RELEASED.lock().unwrap(), 3);

    // The handler collects the image before releasing the parts by the loader.
    // SAFETY: The imitation does not address the device pointer.
    let assembled = unsafe {
        qsee_firmware::with_image(core::ptr::null_mut(), &AlternateFirmware, |metadata, parts, lengths| {
            // Preparation of the image still owns all segments: parallel loading should not
            // bypass the restriction inside the handler.
            assert!(qsee_firmware::ReaderSlot::acquire().is_none());
            let mut output = vec![0; lengths.image as usize];
            image::assemble(metadata, parts, &mut output).unwrap();
            Ok(output)
        })
    }
    .unwrap();
    assert_eq!(&assembled[176..], &[1, 2, 3, 4, 5]);
    assert_eq!(*bindings::RELEASED.lock().unwrap(), 6);

    // The handler error does not leave the firmware files withheld.
    // SAFETY: The imitation does not address the device pointer.
    let result = unsafe {
        qsee_firmware::with_image(core::ptr::null_mut(), &AlternateFirmware, |_, _, _| {
            Err::<(), _>(prelude::EINVAL)
        })
    };
    assert_eq!(result, Err(prelude::EINVAL));
    assert_eq!(*bindings::RELEASED.lock().unwrap(), 9);
    assert!(qsee_firmware::ReaderSlot::acquire().is_some());

    bindings::FILES.lock().unwrap().remove("other.b01");
    // SAFETY: The imitation does not address the device pointer.
    assert!(unsafe { qsee_firmware::inspect(core::ptr::null_mut(), &AlternateFirmware) }.is_err());
    assert_eq!(*bindings::RELEASED.lock().unwrap(), 11);
}

#[test]
fn concurrent_firmware_reads_are_bounded_and_slot_is_released() {
    let _lock = FIRMWARE_TEST_LOCK.lock().unwrap();
    let first = qsee_firmware::ReaderSlot::acquire().unwrap();
    let other = std::thread::spawn(|| qsee_firmware::ReaderSlot::acquire().is_none());
    assert!(other.join().unwrap());
    // The slot also protects with_image, which the bootloader will use.
    // SAFETY: The imitation does not address the device pointer.
    let busy = unsafe { qsee_firmware::with_image(core::ptr::null_mut(), &AlternateFirmware, |_, _, _| Ok(())) };
    assert_eq!(busy, Err(prelude::EBUSY));
    drop(first);
    assert!(qsee_firmware::ReaderSlot::acquire().is_some());
}
