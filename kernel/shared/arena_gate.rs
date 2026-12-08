use core::sync::atomic::{AtomicBool, Ordering};

pub(crate) struct ArenaGate(AtomicBool);

impl ArenaGate {
    pub(crate) const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    pub(crate) fn claim(&self) -> bool {
        !self.0.swap(true, Ordering::AcqRel)
    }
}

#[cfg(test)]
#[path = "arena_gate.tests.rs"]
mod tests;
