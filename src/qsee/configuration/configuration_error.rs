use crate::contract::ApplicationCatalogError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConfigurationError {
    BadVersion,
    InvalidEntry,
    SizeLimit,
    EntryLimit,
    Allocation,
    Catalog(ApplicationCatalogError),
    AccessDenied,
}
