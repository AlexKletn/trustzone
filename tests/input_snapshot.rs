extern crate self as kernel;

pub mod alloc {
    pub mod flags {
        pub const GFP_KERNEL: u32 = 0;
    }
    pub struct KVVec<T: Copy + Into<u8>>(Vec<T>);
    impl<T: Copy + Into<u8>> KVVec<T> {
        pub fn with_capacity(capacity: usize, _: u32) -> Result<Self, i32> {
            Ok(Self(Vec::with_capacity(capacity)))
        }
        pub fn resize(&mut self, size: usize, value: T, _: u32) -> Result<(), i32> {
            self.0.resize(size, value);
            Ok(())
        }
    }
    impl<T: Copy + Into<u8>> core::ops::Deref for KVVec<T> {
        type Target = [T];
        fn deref(&self) -> &[T] {
            &self.0
        }
    }
    impl<T: Copy + Into<u8>> core::ops::DerefMut for KVVec<T> {
        fn deref_mut(&mut self) -> &mut [T] {
            &mut self.0
        }
    }
    impl<T: Copy + Into<u8>> Drop for KVVec<T> {
        fn drop(&mut self) {
            if self.0.iter().any(|byte| (*byte).into() != 0) {
                crate::UNWIPED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
}

pub mod prelude {
    pub type Result<T> = core::result::Result<T, i32>;
}

#[path = "../src/snapshot/mod.rs"]
mod snapshot;

use std::{
    ptr::NonNull,
    sync::atomic::{AtomicUsize, Ordering},
};

static UNWIPED: AtomicUsize = AtomicUsize::new(0);

#[test]
fn snapshot_is_independent_of_shared_memory_and_wiped_on_drop() {
    let mut shared = [1u8, 2, 3, 4];
    let source = NonNull::from(&mut shared[0]);
    let snapshot =
        unsafe { snapshot::InputSnapshot::copy_from_shared(source, shared.len()) }.unwrap();

    shared.fill(9);
    assert_eq!(snapshot.bytes(), &[1, 2, 3, 4]);
    drop(snapshot);
    assert_eq!(UNWIPED.load(Ordering::SeqCst), 0);
}
