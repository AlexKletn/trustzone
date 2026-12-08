// SPDX-License-Identifier: GPL-2.0
//! Checking SCM bundle and the registry on a fake synchronous SCM.

#[allow(dead_code)]
#[path = "scm_layout.rs"]
mod scm_layout;
#[allow(dead_code)]
#[path = "../../../TB371FC-linux/linux-rom/fingerprint/devices/trusted_app/mod.rs"]
mod trusted_app;
#[path = "image.rs"]
mod image;

mod image_owner {
    use crate::image::ImageLengths;
    pub(crate) struct BridgedImage;
    impl BridgedImage {
        pub(crate) fn physical_address(&self) -> u64 {
            0x9000
        }
        pub(crate) fn lengths(&self) -> ImageLengths {
            ImageLengths {
                metadata: 128,
                image: 4096,
            }
        }
    }
}

mod tzmem {
    use core::ffi::c_void;
    pub(crate) struct Exposed(pub usize, pub u64, pub usize);
    impl Exposed {
        pub(crate) unsafe fn addresses(&self) -> (*mut c_void, u64, usize) {
            (self.0 as *mut c_void, self.1, self.2)
        }
    }
}

#[allow(dead_code)]
#[path = "../../../TB371FC-linux/linux-rom/userspace/biometric-tb371fc-provider/kernel/client/scm.rs"]
mod scm;

use core::{
    ffi::{c_char, c_void},
    sync::atomic::{AtomicI32, AtomicUsize, Ordering},
};
use std::sync::Mutex;
use trusted_app::{
    book::Book,
    core::{ApplicationKind, OwnerKey},
    device::GateKey,
    dispatch::{BookLock, Outcome},
};

static LOAD_STATUS: AtomicI32 = AtomicI32::new(0);
static SEND_STATUS: AtomicI32 = AtomicI32::new(0);
static SEND_CALLS: AtomicUsize = AtomicUsize::new(0);
static LOAD_NAME_MATCHED: AtomicUsize = AtomicUsize::new(0);

#[no_mangle]
unsafe extern "C" fn qcom_scm_qseecom_app_start(
    name: *const c_char,
    _: u64,
    _: usize,
    _: usize,
    id: *mut u32,
) -> i32 {
    if unsafe { core::ffi::CStr::from_ptr(name) } == c"test-ta" {
        LOAD_NAME_MATCHED.fetch_add(1, Ordering::SeqCst);
    }
    unsafe { *id = 17 };
    LOAD_STATUS.load(Ordering::SeqCst)
}

#[no_mangle]
unsafe extern "C" fn qcom_scm_qseecom_app_send(
    _: u32,
    _: *mut c_void,
    _: usize,
    _: *mut c_void,
    _: usize,
) -> i32 {
    SEND_CALLS.fetch_add(1, Ordering::SeqCst);
    SEND_STATUS.load(Ordering::SeqCst)
}

struct Locked<'a>(Mutex<Book<'a, 2>>);
impl<'a> BookLock<'a, 2> for Locked<'a> {
    fn with_book<R>(&self, action: impl FnOnce(&mut Book<'a, 2>) -> R) -> R {
        action(&mut self.0.lock().unwrap())
    }
}

#[test]
fn load_binds_id_and_send_keeps_uncertain_ticket() {
    let owner = OwnerKey::new();
    let gate = GateKey::new();
    let mut book = Book::new(&owner, &gate).unwrap();
    book.bind_device().unwrap();
    let mut file = book.open().unwrap();
    let lock = Locked(Mutex::new(book));
    let result = unsafe { scm::dispatch_load(&lock, &file, image_owner::BridgedImage, c"test-ta", ApplicationKind::Fingerprint) };
    assert!(matches!(result, scm::LoadOutcome::Loaded { .. }));
    assert_eq!(LOAD_NAME_MATCHED.load(Ordering::SeqCst), 1);
    lock.with_book(|book| {
        let auth = unsafe { book.authorize(&file) }.unwrap();
        book.bind(&mut file, auth).unwrap();
    });
    let buffers = || scm::SendBuffers {
        request: tzmem::Exposed(0x1000, 0x3000, 128),
        response: tzmem::Exposed(0x2000, 0x4000, 128),
        body: None,
        request_len: 64,
        response_len: 64,
    };
    let rejected = unsafe { scm::dispatch_send(&lock, &file, ApplicationKind::Keymaster, buffers(), |_| panic!("чужой вызов не отправляется")) }.unwrap();
    assert!(matches!(rejected, Outcome::Completed { result: scm::SendResult::Invalid, .. }));
    assert_eq!(SEND_CALLS.load(Ordering::SeqCst), 0);
    // A dummy SCM does not own memory; confirmation simulates completion.
    let result = unsafe { scm::dispatch_send(&lock, &file, ApplicationKind::Fingerprint, buffers(), |_| true) }.unwrap();
    assert!(matches!(result, Outcome::Completed { .. }));
    let result = unsafe { scm::dispatch_send(&lock, &file, ApplicationKind::Fingerprint, buffers(), |_| false) }.unwrap();
    assert!(matches!(result, Outcome::Unknown(_)));
    assert_eq!(SEND_CALLS.load(Ordering::SeqCst), 2);
    assert!(lock
        .with_book(|book| book.unbind_device(file.epoch()))
        .is_err());

    let other_owner = OwnerKey::new();
    let other_gate = GateKey::new();
    let mut other_book = Book::new(&other_owner, &other_gate).unwrap();
    other_book.bind_device().unwrap();
    let other_file = other_book.open().unwrap();
    let other_lock = Locked(Mutex::new(other_book));
    LOAD_STATUS.store(-5, Ordering::SeqCst);
    let failed = unsafe { scm::dispatch_load(&other_lock, &other_file, image_owner::BridgedImage, c"goodixfp", ApplicationKind::Fingerprint) };
    assert!(matches!(failed, scm::LoadOutcome::Unknown { .. }));
    assert!(other_lock
        .with_book(|book| book.unbind_device(other_file.epoch()))
        .is_err());
    LOAD_STATUS.store(0, Ordering::SeqCst);

    let third_owner = OwnerKey::new();
    let third_gate = GateKey::new();
    let mut third_book = Book::new(&third_owner, &third_gate).unwrap();
    third_book.bind_device().unwrap();
    let mut third_file = third_book.open().unwrap();
    let third_lock = Locked(Mutex::new(third_book));
    let loaded = unsafe { scm::dispatch_load(&third_lock, &third_file, image_owner::BridgedImage, c"goodixfp", ApplicationKind::Fingerprint) };
    assert!(matches!(loaded, scm::LoadOutcome::Loaded { .. }));
    third_lock.with_book(|book| {
        let auth = unsafe { book.authorize(&third_file) }.unwrap();
        book.bind(&mut third_file, auth).unwrap();
    });
    SEND_STATUS.store(-5, Ordering::SeqCst);
    let failed_send = unsafe {
        scm::dispatch_send(&third_lock, &third_file, ApplicationKind::Fingerprint, buffers(), |_| {
            panic!("подтверждение недопустимо при ошибке SCM")
        })
    }
    .unwrap();
    assert!(matches!(failed_send, Outcome::Unknown(_)));
    assert!(third_lock
        .with_book(|book| book.unbind_device(third_file.epoch()))
        .is_err());
    SEND_STATUS.store(0, Ordering::SeqCst);

    // Two commands share one admission ticket, which remains held even on success.
    let probe_owner = OwnerKey::new();
    let probe_gate = GateKey::new();
    let mut probe_book = Book::new(&probe_owner, &probe_gate).unwrap();
    probe_book.bind_device().unwrap();
    let mut probe_file = probe_book.open().unwrap();
    let probe_lock = Locked(Mutex::new(probe_book));
    assert!(matches!(
        unsafe { scm::dispatch_load(&probe_lock, &probe_file, image_owner::BridgedImage, c"goodixfp", ApplicationKind::Fingerprint) },
        scm::LoadOutcome::Loaded { .. }
    ));
    probe_lock.with_book(|book| {
        let auth = unsafe { book.authorize(&probe_file) }.unwrap();
        book.bind(&mut probe_file, auth).unwrap();
    });
    let mut allocations = (0..6)
        .map(|i| vec![0u8; if i % 3 == 2 { 0x50000 } else { 128 }])
        .collect::<Vec<_>>();
    for (i, command) in [1000u32, 1001].into_iter().enumerate() {
        let body_phys = 0x100000u32 + (i as u32 * 3 + 2) * 0x100000;
        let header = &mut allocations[i * 3];
        header[..4].copy_from_slice(&body_phys.to_le_bytes());
        header[32..36].copy_from_slice(&command.to_le_bytes());
        let length = if command == 1000 { 544u32 } else { 344u32 };
        header[36..40].copy_from_slice(&length.to_le_bytes());
    }
    let mut make_buffer = |i: usize| {
        tzmem::Exposed(
            allocations[i].as_mut_ptr() as usize,
            0x100000 + i as u64 * 0x100000,
            allocations[i].len(),
        )
    };
    let detect = scm::SendBuffers {
        request: make_buffer(0),
        response: make_buffer(1),
        body: Some(make_buffer(2)),
        request_len: 128,
        response_len: 64,
    };
    let initialize = scm::SendBuffers {
        request: make_buffer(3),
        response: make_buffer(4),
        body: Some(make_buffer(5)),
        request_len: 128,
        response_len: 64,
    };
    let calls_before = SEND_CALLS.load(Ordering::SeqCst);
    let result = unsafe {
        scm::experimental::probe(
            &probe_lock,
            &probe_file,
            scm::experimental::Prepared::from_test(scm::experimental::ProbeBuffers {
                detect,
                initialize,
            }),
        )
    }
    .unwrap();
    match result {
        Outcome::Unknown(pending) => assert!(matches!(
            pending.result(),
            scm::experimental::ProbeResult::Completed {
                application: 0,
                transport: 0,
                ..
            }
        )),
        _ => panic!("результат пробы обязан удерживать допуск"),
    }
    assert_eq!(SEND_CALLS.load(Ordering::SeqCst) - calls_before, 2);
    assert!(probe_lock
        .with_book(|book| book.unbind_device(probe_file.epoch()))
        .is_err());
}
