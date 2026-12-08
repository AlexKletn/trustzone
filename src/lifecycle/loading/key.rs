use core::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug)]
pub(crate) struct LoadKey(AtomicBool);

impl LoadKey {
    pub(crate) const fn new() -> Self { Self(AtomicBool::new(false)) }
    pub(super) fn claim(&self) -> bool {
        self.0.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }
}
