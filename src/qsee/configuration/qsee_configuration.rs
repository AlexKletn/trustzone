#[cfg(not(test))]
use kernel::{alloc::KVec as Vec, prelude::*};

use crate::contract::{
    ApplicationBinding, ApplicationCatalog, ApplicationId,
};
use crate::qsee::ApplicationTarget;

#[cfg(not(test))]
use super::firmware_file::FirmwareFile;
use super::{CallerAccess, ConfigurationError, profile_entry};

const MAX_PROFILE_BYTES: usize = 4096;
const MAX_APPLICATIONS: usize = 16;
const PROFILE_VERSION: &str = "trustzone-qsee-v1";

pub(crate) struct QseeConfiguration {
    bindings: Vec<ApplicationBinding<ApplicationTarget>>,
}

impl QseeConfiguration {
    #[cfg(not(test))]
    pub(crate) fn load() -> Result<Self> {
        let file = FirmwareFile::load()?;
        Self::parse(file.bytes()).map_err(|error| match error {
            ConfigurationError::SizeLimit | ConfigurationError::EntryLimit => E2BIG,
            ConfigurationError::Allocation => ENOMEM,
            _ => EINVAL,
        })
    }

    pub(crate) fn parse(bytes: &[u8]) -> core::result::Result<Self, ConfigurationError> {
        if bytes.len() > MAX_PROFILE_BYTES {
            return Err(ConfigurationError::SizeLimit);
        }
        let text = core::str::from_utf8(bytes).map_err(|_| ConfigurationError::InvalidEntry)?;
        let mut lines = text
            .lines()
            .map(|line| line.trim_ascii())
            .filter(|line| !line.is_empty() && !line.starts_with('#'));
        if lines.next() != Some(PROFILE_VERSION) {
            return Err(ConfigurationError::BadVersion);
        }
        let mut bindings = Vec::new();
        for line in lines {
            if bindings.len() == MAX_APPLICATIONS {
                return Err(ConfigurationError::EntryLimit);
            }
            let binding = profile_entry::parse(line)?;
            #[cfg(test)]
            bindings.push(binding);
            #[cfg(not(test))]
            bindings
                .push(binding, GFP_KERNEL)
                .map_err(|_| ConfigurationError::Allocation)?;
        }
        ApplicationCatalog::new(&bindings).map_err(ConfigurationError::Catalog)?;
        Ok(Self { bindings })
    }

    pub(crate) fn authorize(
        &self,
        id: ApplicationId,
        caller: CallerAccess,
    ) -> core::result::Result<&ApplicationTarget, ConfigurationError> {
        if !caller.allows_qsee() {
            return Err(ConfigurationError::AccessDenied);
        }
        ApplicationCatalog::from_validated(&self.bindings)
            .resolve(id)
            .map_err(ConfigurationError::Catalog)
    }
}
