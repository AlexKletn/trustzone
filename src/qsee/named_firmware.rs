use core::ffi::CStr;
use kernel::prelude::*;
use crate::{firmware_source::FirmwareSource, qsee::FirmwareName};

pub(crate) struct NamedFirmware {
    name: FirmwareName,
    limit: usize,
}

impl NamedFirmware {
    #[cfg(test)]
    pub(crate) fn new(name: &[u8], limit: usize) -> Option<Self> {
        let name = FirmwareName::new(name)?;
        let limit = core::num::NonZeroUsize::new(limit)?;
        Some(Self::from_name(&name, limit))
    }

    pub(super) fn from_name(name: &FirmwareName, limit: core::num::NonZeroUsize) -> Self {
        Self { name: name.clone(), limit: limit.get() }
    }
}

impl FirmwareSource for NamedFirmware {
    fn metadata(&self) -> &CStr {
        self.name.metadata()
    }

    fn segment(&self, index: usize, destination: &mut [u8; 64]) -> Result<()> {
        let name = self.name.segment(index).ok_or(EINVAL)?;
        let bytes = name.as_c_str().to_bytes_with_nul();
        destination[..bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    fn image_limit(&self) -> usize {
        self.limit
    }
}
