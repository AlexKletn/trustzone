use super::{driver_data::DriverData, open_session::open_session, session_context, staging_pool::StagingPool};
use crate::qsee::{DiagnosticMode, ImagePoolAttachment, QseeConfiguration};
use core::{ptr::{NonNull, null_mut}, sync::atomic::{AtomicPtr, Ordering::Relaxed}};
use kernel::{alloc::KBox, bindings, error::from_err_ptr, prelude::*, sync::Arc};

const QSEECOM_IMPLEMENTATION_ID: u32 = 5;

static OPERATIONS: bindings::tee_driver_ops = bindings::tee_driver_ops {
    get_version: Some(version),
    open: Some(session_context::open),
    close_context: Some(session_context::close_context),
    release: Some(session_context::release),
    open_session: Some(open_session),
    close_session: Some(session_context::close_session),
    invoke_func: Some(super::invoke::invoke),
    ..unsafe { core::mem::zeroed() }
};

unsafe extern "C" fn version(
    _: *mut bindings::tee_device,
    output: *mut bindings::tee_ioctl_version_data,
) {
    unsafe {
        output.write(bindings::tee_ioctl_version_data {
            impl_id: QSEECOM_IMPLEMENTATION_ID,
            impl_caps: 0,
            gen_caps: 0,
        });
    }
}

pub(crate) struct Registration {
    device: AtomicPtr<bindings::tee_device>,
    _descriptor: KBox<bindings::tee_desc>,
    _pool: StagingPool,
    driver_data: KBox<DriverData>,
}

// SAFETY: The module owns the registration. Linux TEE synchronizes unregister.
unsafe impl Send for Registration {}
// SAFETY: The descriptor is immutable, and the registration pointer is revoked once.
unsafe impl Sync for Registration {}

impl Registration {
    pub(crate) fn new(
        module: &'static ThisModule,
        configuration: QseeConfiguration,
        attachment: Arc<ImagePoolAttachment>,
        diagnostic: DiagnosticMode,
    ) -> Result<Self> {
        let driver_data = KBox::new(DriverData::new(configuration, attachment, diagnostic)?, GFP_KERNEL)?;
        let descriptor = KBox::new(
            bindings::tee_desc {
                name: c"trustzone-qsee".as_ptr(),
                ops: &OPERATIONS,
                owner: module.as_ptr(),
                flags: 0,
            },
            GFP_KERNEL,
        )?;
        let mut pool = StagingPool::new()?;
        let data_ptr = core::ptr::from_ref(&*driver_data).cast_mut().cast();
        let device = from_err_ptr(unsafe {
            bindings::tee_device_alloc(&*descriptor, null_mut(), pool.as_ptr(), data_ptr)
        })?;
        let device = NonNull::new(device).ok_or(ENODEV)?;
        let registration = Self {
            device: AtomicPtr::new(device.as_ptr()),
            _descriptor: descriptor,
            _pool: pool,
            driver_data,
        };
        kernel::error::to_result(unsafe { bindings::tee_device_register(device.as_ptr()) })?;
        Ok(registration)
    }

    pub(crate) fn unregister(&self) {
        self.driver_data.gate.close();
        let device = self.device.swap(null_mut(), Relaxed);
        // SAFETY: A non-null pointer belongs to this registration. NULL is allowed.
        unsafe { bindings::tee_device_unregister(device) };
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.unregister();
    }
}
