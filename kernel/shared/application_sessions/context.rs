use super::OwnerKey;

/// Context cannot be copied or created outside the registry.
#[must_use]
#[derive(Debug)]
pub struct Context<'a> {
    pub(super) owner: &'a OwnerKey,
    pub(super) slot: usize,
    pub(super) serial: u64,
}

impl Context<'_> {
    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }
}
