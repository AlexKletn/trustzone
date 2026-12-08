use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub(super) struct AdmissionGate(AtomicBool);

impl AdmissionGate {
    pub(super) const fn new() -> Self {
        Self(AtomicBool::new(true))
    }

    pub(super) fn admit(&self) -> bool {
        self.0.compare_exchange(true, true, Relaxed, Relaxed).is_ok()
    }

    pub(super) fn close(&self) {
        self.0.store(false, Relaxed);
    }
}
