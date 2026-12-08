use core::ptr::{NonNull, null_mut};
use kernel::{bindings, prelude::*};
use super::node::Node;

const REMOVE_WITH_CONSUMER: u32 = 1 << 1;

unsafe extern "C" {
    fn of_find_device_by_node(node: *mut bindings::device_node) -> *mut bindings::platform_device;
}

pub(crate) struct ScmSupplier(NonNull<bindings::device>);

impl ScmSupplier {
    pub(crate) fn find() -> Result<Self> {
        // SAFETY: OF transmits a link belonging to Node.
        let node = unsafe {
            Node::new(bindings::of_find_compatible_node(null_mut(), null_mut(), c"qcom,scm".as_ptr()).cast())
        }.ok_or(ENODEV)?;
        // SAFETY: Node holds the reference until the lookup completes.
        let supplier = NonNull::new(unsafe { of_find_device_by_node(node.as_ptr().cast()) })
            .ok_or(EPROBE_DEFER)?;
        // SAFETY: The search returned a link to the built-in device.
        let device = unsafe { &raw mut (*supplier.as_ptr()).dev };
        Ok(Self(NonNull::new(device).ok_or(ENODEV)?))
    }

    /// # Safety
    /// Consumer is valid, the call is executed in its probe.
    pub(crate) unsafe fn link_consumer(&self, consumer: *mut bindings::device) -> Result {
        let supplier = self.0.as_ptr();
        // SAFETY: The device is held by a link, mutex is its device lock.
        let lock = unsafe { &raw mut (*supplier).mutex };
        if unsafe { bindings::mutex_trylock(lock) } == 0 {
            return Err(EPROBE_DEFER);
        }
        // SAFETY: The device lock serializes the unbind check with adding the device link.
        let result = unsafe {
            if !bindings::device_is_bound(supplier)
                || (*supplier).links.status != bindings::dl_dev_state_DL_DEV_DRIVER_BOUND
            {
                Err(EPROBE_DEFER)
            } else if bindings::device_link_add(consumer, supplier, REMOVE_WITH_CONSUMER).is_null() {
                Err(ENODEV)
            } else {
                Ok(())
            }
        };
        unsafe { bindings::mutex_unlock(lock) };
        result
    }
}

impl Drop for ScmSupplier {
    fn drop(&mut self) {
        // SAFETY: We return the link received when searching for the platform device.
        unsafe { bindings::put_device(self.0.as_ptr()) };
    }
}
