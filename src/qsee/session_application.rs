use kernel::prelude::*;

use super::{
    resident_application::ResidentApplication, ApplicationTarget, FirmwareSession,
    ImagePoolAttachment, PreparedCommand,
};
use crate::core::{ApplicationId, ApplicationKind};

pub(crate) struct SessionApplication<L: 'static>(Ownership<L>);

enum Ownership<L: 'static> {
    Resident(ResidentApplication<L>),
    Firmware(FirmwareSession<L>),
}

impl<L: 'static> SessionApplication<L> {
    /// # Safety
    /// The lease holds SCM and the CMA attachment. The boot profile excludes
    /// conflicting loaders and ensures resident app IDs remain valid during calls.
    pub(crate) unsafe fn open(
        pool: &ImagePoolAttachment,
        target: &ApplicationTarget,
        lease: L,
    ) -> Result<Self> {
        match target {
            ApplicationTarget::Resident(name) | ApplicationTarget::BootResident(name) => {
                ResidentApplication::open(*name, lease)
                    .map(Ownership::Resident)
                    .map(Self)
            }
            ApplicationTarget::Firmware { .. } => unsafe { pool.open_firmware(target, lease) }
                .map(Ownership::Firmware)
                .map(Self),
        }
    }

    pub(crate) fn identity(&self) -> Result<(ApplicationKind, ApplicationId)> {
        match &self.0 {
            Ownership::Resident(app) => app.identity(),
            Ownership::Firmware(app) => app.identity(),
        }
    }

    pub(crate) fn validate(&self) -> Result {
        match &self.0 {
            Ownership::Resident(app) => app.validate(),
            Ownership::Firmware(_) => Ok(()),
        }
    }

    /// # Safety
    /// The call is admitted, serialized with close, and the caller retains
    /// buffers on error. A resident app must remain loaded during the call.
    pub(crate) unsafe fn invoke(&self, command: &mut PreparedCommand) -> Result {
        match &self.0 {
            Ownership::Resident(app) => unsafe { app.invoke(command) },
            Ownership::Firmware(app) => unsafe { app.invoke(command) },
        }
    }

    /// # Safety
    /// All calls from this session have completed and SCM is still available.
    pub(crate) unsafe fn close(self) -> Result {
        match self.0 {
            Ownership::Resident(_) => Ok(()),
            Ownership::Firmware(app) => unsafe { ImagePoolAttachment::close_firmware(app) },
        }
    }
}
