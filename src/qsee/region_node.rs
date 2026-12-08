use core::ffi::{c_char, c_void};
use kernel::{bindings, prelude::*};
use super::{node::Node, pool_region::PoolRegion};

unsafe extern "C" {
    fn __of_parse_phandle_with_args(node: *const c_void, name: *const c_char, cells: *const c_char, count: i32, index: i32, out: *mut c_void) -> i32;
    fn of_device_is_available(node: *const c_void) -> bool;
    fn of_device_is_compatible(node: *const c_void, compatible: *const c_char) -> i32;
    fn of_property_read_bool(node: *const c_void, name: *const c_char) -> bool;
    fn of_reserved_mem_region_to_resource(node: *const c_void, index: i32, resource: *mut bindings::resource) -> i32;
}

#[cfg(test)]
pub(super) unsafe fn inspect(device: *mut bindings::device) -> Result<PoolRegion> {
    let source = unsafe { (*device).of_node };
    unsafe { inspect_node(source.cast()) }
}

pub(super) unsafe fn inspect_node(source: *const c_void) -> Result<PoolRegion> {
    if source.is_null() || !unsafe { of_device_is_available(source) } { return Err(ENODEV); }
    let mut args: bindings::of_phandle_args = unsafe { core::mem::zeroed() };
    let status = unsafe {
        __of_parse_phandle_with_args(source.cast(), c"memory-region".as_ptr(), core::ptr::null(), 0, 0, (&mut args as *mut bindings::of_phandle_args).cast())
    };
    if status != 0 { return Err(if status < 0 { Error::from_errno(status) } else { EINVAL }); }
    let node = unsafe { Node::new(args.np.cast()) }.ok_or(ENODEV)?;
    let valid = unsafe {
        of_device_is_available(node.as_ptr())
            && of_device_is_compatible(node.as_ptr(), c"shared-dma-pool".as_ptr()) != 0
            && of_property_read_bool(node.as_ptr(), c"reusable".as_ptr())
            && !of_property_read_bool(node.as_ptr(), c"no-map".as_ptr())
    };
    if !valid { return Err(ENODEV); }
    let mut resource: bindings::resource = unsafe { core::mem::zeroed() };
    let status = unsafe { of_reserved_mem_region_to_resource(source.cast(), 0, &mut resource) };
    if status != 0 { return Err(if status < 0 { Error::from_errno(status) } else { EINVAL }); }
    PoolRegion::from_inclusive(resource.start as u64, resource.end as u64, bindings::PAGE_SIZE as u64).ok_or(EINVAL)
}
