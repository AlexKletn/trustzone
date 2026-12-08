use core::num::NonZeroU32;

#[must_use]
pub(super) struct RunningApplication(NonZeroU32);

impl RunningApplication {
    pub(super) fn from_started(id: NonZeroU32) -> Self {
        Self(id)
    }

    pub(super) fn id(&self) -> u32 {
        self.0.get()
    }

    pub(super) fn identity(&self) -> crate::core::ApplicationId {
        crate::core::ApplicationId(self.0)
    }
}
