use super::{FirmwareName, ResidentName};
use core::num::NonZeroUsize;

pub(crate) enum ApplicationTarget {
    Resident(ResidentName),
    BootResident(ResidentName),
    Firmware {
        name: ResidentName,
        image: FirmwareName,
        image_limit: NonZeroUsize,
    },
}

impl ApplicationTarget {
    pub(crate) fn name(&self) -> &ResidentName {
        match self {
            Self::Resident(name) | Self::BootResident(name) | Self::Firmware { name, .. } => name,
        }
    }
}
