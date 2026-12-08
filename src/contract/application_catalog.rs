use super::{ApplicationBinding, ApplicationCatalogError, ApplicationId};

#[derive(Debug)]
pub(crate) struct ApplicationCatalog<'a, T> {
    bindings: &'a [ApplicationBinding<T>],
}

impl<'a, T> ApplicationCatalog<'a, T> {
    pub(crate) fn new(bindings: &'a [ApplicationBinding<T>]) -> Result<Self, ApplicationCatalogError> {
        for (index, binding) in bindings.iter().enumerate() {
            if bindings[..index].iter().any(|previous| previous.id == binding.id) {
                return Err(ApplicationCatalogError::DuplicateId);
            }
        }
        Ok(Self::from_validated(bindings))
    }

    pub(crate) fn from_validated(bindings: &'a [ApplicationBinding<T>]) -> Self {
        Self { bindings }
    }

    pub(crate) fn resolve(&self, id: ApplicationId) -> Result<&'a T, ApplicationCatalogError> {
        self.bindings.iter()
            .find(|binding| binding.id == id)
            .map(|binding| &binding.target)
            .ok_or(ApplicationCatalogError::UnknownId)
    }
}
