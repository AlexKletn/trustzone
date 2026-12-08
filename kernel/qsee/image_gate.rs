use core::sync::atomic::{AtomicU8, Ordering};

const AVAILABLE: u8 = 0;
const PREPARING: u8 = 1;
const EXPOSED: u8 = 2;

pub(crate) struct ImageGate(AtomicU8);

impl ImageGate {
    pub(crate) const fn new() -> Self {
        Self(AtomicU8::new(AVAILABLE))
    }

    pub(crate) fn begin(&self) -> Option<ImageAttempt<'_>> {
        self.0.compare_exchange(AVAILABLE, PREPARING, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| ImageAttempt(self))
    }
}

pub(crate) struct ImageAttempt<'a>(&'a ImageGate);

impl ImageAttempt<'_> {
    pub(crate) fn expose(&self) {
        self.0.0.store(EXPOSED, Ordering::Release);
    }
}

impl Drop for ImageAttempt<'_> {
    fn drop(&mut self) {
        let _ = self.0.0.compare_exchange(PREPARING, AVAILABLE, Ordering::AcqRel, Ordering::Acquire);
    }
}

#[cfg(test)]
#[path = "image_gate.tests.rs"]
mod tests;
