use super::ApplicationCatalogError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ApplicationId([u8; 16]);

impl ApplicationId {
    pub(crate) fn new(uuid: [u8; 16]) -> Result<Self, ApplicationCatalogError> {
        if uuid == [0; 16] {
            return Err(ApplicationCatalogError::NilId);
        }
        Ok(Self(uuid))
    }
}
