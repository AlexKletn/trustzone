use core::ffi::c_void;

unsafe extern "C" {
    fn of_node_put(node: *mut c_void);
}

pub(super) struct Node(*mut c_void);

impl Node {
    /// # Safety
    /// A non-null pointer must carry a reference that can be released through of_node_put.
    pub(super) unsafe fn new(pointer: *mut c_void) -> Option<Self> {
        (!pointer.is_null()).then_some(Self(pointer))
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        unsafe { of_node_put(self.0) };
    }
}
