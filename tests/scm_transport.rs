#[path = "../kernel/qsee/scm_layout.rs"]
mod scm_layout;

mod image_owner {
    pub(crate) struct BridgedImage;
    pub(crate) struct Lengths { pub metadata: usize, pub image: usize }
    impl BridgedImage {
        pub(crate) fn lengths(&self) -> Lengths { Lengths { metadata: 128, image: 256 } }
        pub(crate) fn physical_address(&self) -> u64 { 0x9000 }
    }
}

mod tzmem {
    pub(crate) struct Exposed(pub usize, pub u64, pub usize);
    impl Exposed {
        pub(crate) unsafe fn addresses(&self) -> (*mut core::ffi::c_void, u64, usize) {
            (self.0 as *mut core::ffi::c_void, self.1, self.2)
        }
    }
}

#[path = "../kernel/qsee/scm.rs"]
mod scm;

use core::{ffi::{c_char, c_void}, sync::atomic::{AtomicUsize, Ordering}};
static SEND_CALLS: AtomicUsize = AtomicUsize::new(0);

#[unsafe(no_mangle)]
unsafe extern "C" fn qcom_scm_qseecom_app_start(_: *const c_char, _: u64, _: usize, _: usize, id: *mut u32) -> i32 {
    unsafe { *id = 7 };
    0
}

#[unsafe(no_mangle)]
unsafe extern "C" fn qcom_scm_qseecom_app_send(_: u32, _: *mut c_void, _: usize, _: *mut c_void, _: usize) -> i32 {
    SEND_CALLS.fetch_add(1, Ordering::SeqCst);
    -5
}

#[test]
fn transport_rejects_invalid_ranges_before_scm_and_reports_actual_status() {
    let request = tzmem::Exposed(0x1000, 0x3000, 128);
    let response = tzmem::Exposed(0x2000, 0x4000, 128);
    assert!(matches!(unsafe { scm::send(0, &request, 64, &response, 64) }, scm::SendResult::Invalid));
    assert!(matches!(unsafe { scm::send(7, &request, 129, &response, 64) }, scm::SendResult::Invalid));
    assert_eq!(SEND_CALLS.load(Ordering::SeqCst), 0);
    assert!(matches!(unsafe { scm::send(7, &request, 64, &response, 64) }, scm::SendResult::Observed(-5)));
    assert_eq!(SEND_CALLS.load(Ordering::SeqCst), 1);
    let loaded = unsafe { scm::load(&image_owner::BridgedImage, c"example") };
    assert_eq!((loaded.status, loaded.app_id), (0, 7));
}
