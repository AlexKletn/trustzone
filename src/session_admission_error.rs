use crate::{contract::ApplicationCatalogError, lifecycle};

#[derive(Debug)]
pub(crate) enum SessionAdmissionError {
    Catalog(ApplicationCatalogError),
    AccessDenied,
    Lifecycle(lifecycle::Error),
}
