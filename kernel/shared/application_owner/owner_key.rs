use core::sync::atomic::AtomicBool;

/// Non-repeatable key: The repeat owner of the same key is prohibited forever.
#[derive(Debug)]
pub struct OwnerKey {
    pub(super) claimed: AtomicBool,
}

impl OwnerKey {
    pub const fn new() -> Self {
        Self {
            claimed: AtomicBool::new(false),
        }
    }
}

impl Default for OwnerKey {
    fn default() -> Self {
        Self::new()
    }
}
